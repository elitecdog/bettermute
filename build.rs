// Embed the same five waveform bars as the window header. Build the two
// Windows icon resources directly so GNU builds need no external SDK tools.
use std::{env, fs, path::PathBuf};
fn word(v: &mut Vec<u8>, n: usize) {
    v.extend((n as u16).to_le_bytes())
}
fn int(v: &mut Vec<u8>, n: usize) {
    v.extend((n as u32).to_le_bytes())
}
fn icon(n: usize) -> Vec<u8> {
    let mut v = vec![];
    for x in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
        int(&mut v, x)
    }
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0usize; 4];
            for j in 0..4 {
                for i in 0..4 {
                    let sample = |a: usize, b: usize| {
                        (((a * 4 + b) as f32 + 0.5) / (n * 4) as f32 - 0.5) * 52.
                    };
                    let (u, t) = (sample(x, i), sample(y, j).abs());
                    let mut color = if ((u.abs() - 15.).max(0.)).hypot((t - 15.).max(0.)) <= 11. {
                        [38, 21, 29, 255]
                    } else {
                        [0; 4]
                    };
                    for (k, h) in [14., 30., 42., 24., 12.].iter().enumerate() {
                        if (u - (k as f32 - 2.) * 9.).hypot((t - h / 2. + 3.).max(0.)) <= 3. {
                            color = if k < 2 {
                                [151, 190, 255, 255]
                            } else {
                                [255, 182, 217, 255]
                            };
                        }
                    }
                    for c in 0..4 {
                        sum[c] += color[c]
                    }
                }
            }
            for c in sum {
                v.push((c / 16) as u8)
            }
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
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut images = vec![];
    let mut group = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    for (i, n) in sizes.iter().copied().enumerate() {
        let bitmap = icon(n);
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
