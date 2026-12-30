//! Compile a small native Explorer icon and version resource using the Windows SDK.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let sdk = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            fs::read_dir(sdk)
                .ok()?
                .flatten()
                .map(|d| d.path().join("x64/rc.exe"))
                .filter(|p| p.is_file())
                .max()
        })
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let body = format!(
        r#"1 ICON "MousePulse.ico"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "MousePulse"
   VALUE "CompanyName", "MousePulse contributors"
   VALUE "ProductName", "MousePulse"
   VALUE "ProductVersion", "{version}"
   VALUE "FileVersion", "{version}"
   VALUE "OriginalFilename", "MousePulse.exe"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END"#
    );
    fs::write(out.join("MousePulse.rc"), body).unwrap();
    fs::write(out.join("MousePulse.ico"), icon()).unwrap();
    let status = Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "/foMousePulse.res", "MousePulse.rc"])
        .status()
        .expect("Install Windows SDK or set RC to rc.exe");
    assert!(status.success(), "Resource compiler failed");
    println!(
        "cargo:rustc-link-arg-bin=mousepulse={}",
        out.join("MousePulse.res").display()
    );
}

fn icon() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = vec![];
    for n in sizes {
        let offset = 6 + 16 * sizes.len() + data.len();
        let mask = n.div_ceil(32) * 4 * n;
        let bytes = 40 + n * n * 4 + mask;
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(bytes.to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        for value in [40, n, n * 2, 0x200001, 0, n * n * 4, 0, 0, 0, 0] {
            data.extend(value.to_le_bytes())
        }
        for y in (0..n).rev() {
            for x in 0..n {
                let mut count = 0;
                let mut ink = 0;
                for j in 0..4 {
                    for i in 0..4 {
                        let px = ((x * 4 + i) as f32 + 0.5) / (n * 4) as f32 - 0.5;
                        let py = ((y * 4 + j) as f32 + 0.5) / (n * 4) as f32 - 0.5;
                        if (px.abs() - 0.28).max(0.).hypot((py.abs() - 0.28).max(0.)) > 0.20 {
                            continue;
                        }
                        count += 1;
                        let dist = px.hypot((py.abs() - 0.11).max(0.));
                        if (dist - 0.203).abs() < 0.037
                            || px.hypot((py + 0.18).abs().max(0.12) - 0.12) < 0.032
                        {
                            ink += 1
                        }
                    }
                }
                let mix = |a: u32, b: u32| ((a * (count - ink) + b * ink) / count.max(1)) as u8;
                data.extend([
                    mix(46, 180),
                    mix(34, 246),
                    mix(24, 105),
                    (count * 255 / 16) as u8,
                ]);
            }
        }
        data.resize(data.len() + mask as usize, 0);
    }
    ico.extend(data);
    ico
}
