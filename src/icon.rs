/// App icon: a rounded violet tile with a vault dial. Also used by build.rs for the .exe icon.
pub fn make_icon(n: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0f32; 4];
            for sy in 0..3 {
                for sx in 0..3 {
                    let u = (x as f32 + (sx as f32 + 0.5) / 3.0) / n as f32 - 0.5;
                    let v = (y as f32 + (sy as f32 + 0.5) / 3.0) / n as f32 - 0.5;
                    let (qx, qy) = ((u.abs() - 0.28).max(0.0), (v.abs() - 0.28).max(0.0));
                    if (qx * qx + qy * qy).sqrt() > 0.20 {
                        continue;
                    }
                    let t = (u + v + 1.0) / 2.0;
                    let mut c = [124.0 - 90.0 * t, 108.0 + 103.0 * t, 255.0 - 17.0 * t];
                    let r = (u * u + v * v).sqrt();
                    let spoke = (u.abs() < 0.035 || v.abs() < 0.035) && r < 0.25;
                    if (r > 0.21 && r < 0.29) || r < 0.08 || spoke {
                        c = [255.0; 3];
                    }
                    for i in 0..3 {
                        acc[i] += c[i];
                    }
                    acc[3] += 1.0;
                }
            }
            let k = acc[3].max(1.0);
            out.extend([(acc[0] / k) as u8, (acc[1] / k) as u8, (acc[2] / k) as u8, (acc[3] / 9.0 * 255.0) as u8]);
        }
    }
    out
}
