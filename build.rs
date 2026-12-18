// Compile the original N01 proof into native Windows icon resources.
use std::{env, fs, path::PathBuf};
fn word(v: &mut Vec<u8>, n: usize) {
    v.extend((n as u16).to_le_bytes())
}
fn int(v: &mut Vec<u8>, n: usize) {
    v.extend((n as u32).to_le_bytes())
}
fn artwork() -> Vec<u8> {
    let mut reader = png::Decoder::new(&include_bytes!("assets/N01.png")[..])
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(
        (info.width, info.height, info.color_type, info.bit_depth),
        (1254, 1254, png::ColorType::Rgb, png::BitDepth::Eight)
    );
    pixels
}
fn icon(n: usize, pixels: &[u8], header: bool) -> Vec<u8> {
    let mut v = vec![];
    for x in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
        int(&mut v, x)
    }
    // The header uses a closer viewport on the same N01 proof.
    let (left, top, width, height) = if header {
        (222, 148, 756, 756)
    } else {
        (153, 55, 946, 950)
    };
    for y in (0..n).rev() {
        for x in 0..n {
            let mut sum = [0usize; 3];
            let mut count = 0;
            for sy in y * height / n..(y + 1) * height / n {
                for sx in x * width / n..(x + 1) * width / n {
                    let start = ((top + sy) * 1254 + left + sx) * 3;
                    let rgb = &pixels[start..start + 3];
                    // Key out only the exterior plum in the header, keeping the dark
                    // eyes and speaker grille inside the face opaque.
                    let face = (left + sx >= 530 && left + sx <= 800)
                        && (top + sy >= 430 && top + sy <= 800);
                    if rgb[1] > 210 || (header && !face && rgb[1] < 90) {
                        continue;
                    }
                    for c in 0..3 {
                        sum[c] += rgb[2 - c] as usize;
                    }
                    count += 1;
                }
            }
            let samples =
                ((y + 1) * height / n - y * height / n) * ((x + 1) * width / n - x * width / n);
            for c in sum {
                v.push((c / count.max(1)) as u8);
            }
            v.push((255 * count / samples) as u8);
        }
    }
    v.resize(v.len() + n * n.div_ceil(32) * 4, 0);
    v
}
fn directory(v: &mut Vec<u8>, entries: &[(usize, usize)]) {
    v.extend([0; 14]);
    word(v, entries.len());
    for &(id, offset) in entries {
        int(v, id);
        int(v, offset)
    }
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/N01.png");
    let pixels = artwork();
    // Keep the header out of the shell icon group.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("header.dib"), icon(52, &pixels, true)).unwrap();
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut images = vec![];
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, n) in sizes.iter().copied().enumerate() {
        let bitmap = icon(n, &pixels, false);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        int(&mut group, bitmap.len());
        word(&mut group, i + 1);
        images.push(bitmap);
    }
    images.push(group);
    let count = images.len();
    let sub = 0x80000000;
    let group_dir = 32 + 16 + 8 * sizes.len();
    let langs = group_dir + 24;
    let entries = langs + 24 * count;
    let mut section = vec![];
    directory(&mut section, &[(3, sub + 32), (14, sub + group_dir)]);
    directory(
        &mut section,
        &(0..sizes.len())
            .map(|i| (i + 1, sub + langs + 24 * i))
            .collect::<Vec<_>>(),
    );
    directory(&mut section, &[(1, sub + langs + 24 * sizes.len())]);
    for i in 0..count {
        directory(&mut section, &[(0, entries + 16 * i)])
    }
    let mut offset = entries + 16 * count;
    for data in &images {
        int(&mut section, offset);
        int(&mut section, data.len());
        section.extend([0; 8]);
        offset += data.len();
    }
    for data in images {
        section.extend(data)
    }
    // AMD64 COFF, one read-only .rsrc section. Each data RVA is
    // relative to the section symbol (IMAGE_REL_AMD64_ADDR32NB).
    let mut obj = vec![];
    word(&mut obj, 0x8664);
    word(&mut obj, 1);
    int(&mut obj, 0);
    int(&mut obj, 60 + section.len() + 10 * count);
    int(&mut obj, 1);
    int(&mut obj, 0);
    obj.extend(b".rsrc\0\0\0");
    obj.extend([0; 8]);
    int(&mut obj, section.len());
    int(&mut obj, 60);
    int(&mut obj, 60 + section.len());
    int(&mut obj, 0);
    word(&mut obj, count);
    word(&mut obj, 0);
    int(&mut obj, 0x40300040);
    obj.extend(section);
    for i in 0..count {
        int(&mut obj, entries + i * 16);
        int(&mut obj, 0);
        word(&mut obj, 3)
    }
    obj.extend(b".rsrc\0\0\0");
    int(&mut obj, 0);
    word(&mut obj, 1);
    word(&mut obj, 0);
    obj.extend([3, 0]);
    int(&mut obj, 4);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.obj");
    fs::write(&path, obj).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
}
