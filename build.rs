use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=app.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // Both processes run the same binary. Only a UI session needs graphics.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=delayimp");
        for dll in ["d2d1", "d3d11", "dwmapi"] {
            println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
        }
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("app.ico"), icon()).unwrap();
    let sdk =
        find_msvc_tools::find_windows_sdk(env::consts::ARCH).expect("Install the Windows SDK");
    let rc = sdk
        .path()
        .map(|p| p.join("rc.exe"))
        .find(|p| p.exists())
        .expect("Windows SDK rc.exe");
    let res = out.join("app.res");
    let result = Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "/fo", "app.res"])
        .arg(std::path::absolute("app.rc").unwrap())
        .status()
        .expect("Run Windows resource compiler");
    assert!(result.success(), "Could not build Windows resources");
    println!("cargo:rustc-link-arg={}", res.display());
}

// An opaque viewfinder with a gold shutter. Rasterize each size separately so
// Explorer, the title bar and the notification area get a matching icon.
fn icon() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for n in sizes {
        let mask_stride = n.div_ceil(32) * 4;
        let length = 40 + (n * 4 + mask_stride) * n;
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(length.to_le_bytes());
        ico.extend(((6 + sizes.len() * 16 + images.len()) as u32).to_le_bytes());
        for v in [40, n, n * 2, 0x0020_0001, 0, n * n * 4, 0, 0, 0, 0] {
            images.extend(v.to_le_bytes());
        }
        let mut mask = vec![0; (mask_stride * n) as usize];
        for y in 0..n {
            for x in 0..n {
                let mut color = [0u32; 4];
                for j in 0..4 {
                    for i in 0..4 {
                        let offset = |v, s| {
                            ((v as f32 + (s as f32 + 0.5) / 4.0) * 16.0 / n as f32 - 8.0).abs()
                        };
                        let a = offset(x, i);
                        let b = offset(y, j);
                        if (a - 4.0).max(0.0).hypot((b - 4.0).max(0.0)) > 3.95 {
                            continue;
                        }
                        let rgb = if a.hypot(b) <= 2.45 {
                            [255, 207, 104]
                        } else if a.max(b) <= 5.55 && a.max(b) > 3.8 && a.min(b) > 1.65 {
                            [255, 255, 255]
                        } else {
                            [42, 43, 53]
                        };
                        for k in 0..3 {
                            color[k] += rgb[k];
                        }
                        color[3] += 1;
                    }
                }
                let [r, g, b, count] = color;
                if count == 0 {
                    mask[(y * mask_stride + x / 8) as usize] |= 0x80 >> (x % 8);
                }
                let channel = |v: u32| (v / count.max(1)) as u8;
                images.extend([channel(b), channel(g), channel(r), (count * 255 / 16) as u8]);
            }
        }
        images.extend(mask);
    }
    ico.extend(images);
    ico
}
