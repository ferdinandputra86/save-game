include!("src/icon.rs");

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let path = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("savevault.ico");
    std::fs::write(&path, ico(&[16, 32, 48, 64, 128, 256])).expect("write icon");
    let mut res = winresource::WindowsResource::new();
    res.set_icon(path.to_str().unwrap());
    res.set("ProductName", "SaveVault");
    res.set("FileDescription", "SaveVault - backup save game");
    res.compile().expect("failed to embed the icon");
}

fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&n| {
            let rgba = make_icon(n);
            let mut d = Vec::new();
            for v in [40u32, n, n * 2] {
                d.extend(v.to_le_bytes());
            }
            d.extend(1u16.to_le_bytes());
            d.extend(32u16.to_le_bytes());
            d.extend([0u8; 24]);
            for y in (0..n).rev() {
                for x in 0..n {
                    let p = &rgba[((y * n + x) * 4) as usize..][..4];
                    d.extend([p[2], p[1], p[0], p[3]]);
                }
            }
            d.resize(d.len() + (n.div_ceil(32) * 4 * n) as usize, 0);
            d
        })
        .collect();
    let mut out = vec![0, 0, 1, 0];
    out.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&n, img) in sizes.iter().zip(&images) {
        let b = if n >= 256 { 0 } else { n as u8 };
        out.extend([b, b, 0, 0, 1, 0, 32, 0]);
        out.extend((img.len() as u32).to_le_bytes());
        out.extend(offset.to_le_bytes());
        offset += img.len() as u32;
    }
    images.iter().for_each(|i| out.extend(i));
    out
}
