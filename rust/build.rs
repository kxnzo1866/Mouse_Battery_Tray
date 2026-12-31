// Embeds the icon, version information and manifest into the exe.
// The GNU toolchain installed by rustup has no resource compiler, so the object file (COFF, one .rsrc
// section) is written here directly.

use std::{env, fs, path::PathBuf};

const ICON: u32 = 3;
const GROUP_ICON: u32 = 14;
const VERSION: u32 = 16;
const MANIFEST: u32 = 24;

const MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
  </windowsSettings></application>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../app.ico");
    let mut res: Vec<(u32, u32, Vec<u8>)> = Vec::new();

    // .ico file: the images become ICON resources, the directory a GROUP_ICON.
    let ico = fs::read("../app.ico").expect("app.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let e = &ico[6 + i * 16..22 + i * 16];
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let at = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        res.push((ICON, i as u32 + 1, ico[at..at + size].to_vec()));
        group.extend_from_slice(&e[..12]);
        group.extend_from_slice(&(i as u16 + 1).to_le_bytes());
    }
    res.push((GROUP_ICON, 1, group));
    res.push((VERSION, 1, version_info()));
    res.push((MANIFEST, 1, MANIFEST_XML.as_bytes().to_vec()));

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("resources.o");
    fs::write(&out, coff(&res)).unwrap();
    println!("cargo:rustc-link-arg={}", out.display());
}

// Resource tree: type -> id -> language -> data.
fn coff(res: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut types: Vec<u32> = res.iter().map(|r| r.0).collect();
    types.dedup();
    let dir = |n: usize| 16 + 8 * n;
    let type_dirs: Vec<Vec<usize>> = types.iter().map(|t| (0..res.len()).filter(|&i| res[i].0 == *t).collect()).collect();
    let ids_at = dir(types.len());
    let lang_at = ids_at + type_dirs.iter().map(|d| dir(d.len())).sum::<usize>();
    let entry_at = lang_at + res.len() * dir(1);
    let mut data_at = entry_at + res.len() * 16;

    let mut s: Vec<u8> = Vec::new();
    let put = |s: &mut Vec<u8>, v: u32| s.extend_from_slice(&v.to_le_bytes());
    let head = |s: &mut Vec<u8>, n: usize| {
        s.extend_from_slice(&[0; 14]);
        s.extend_from_slice(&(n as u16).to_le_bytes());
    };
    const SUB: u32 = 0x8000_0000;

    head(&mut s, types.len());
    let mut at = ids_at;
    for (t, d) in types.iter().zip(&type_dirs) {
        put(&mut s, *t);
        put(&mut s, at as u32 | SUB);
        at += dir(d.len());
    }
    for d in &type_dirs {
        head(&mut s, d.len());
        for &i in d {
            put(&mut s, res[i].1);
            put(&mut s, (lang_at + i * dir(1)) as u32 | SUB);
        }
    }
    for i in 0..res.len() {
        head(&mut s, 1);
        put(&mut s, 0x409);
        put(&mut s, (entry_at + i * 16) as u32);
    }
    let mut relocs = Vec::new();
    for r in res {
        relocs.push(s.len() as u32);
        put(&mut s, data_at as u32);
        put(&mut s, r.2.len() as u32);
        put(&mut s, 0);
        put(&mut s, 0);
        data_at += (r.2.len() + 7) & !7;
    }
    for r in res {
        s.extend_from_slice(&r.2);
        while s.len() % 8 != entry_at % 8 {
            s.push(0);
        }
    }

    let raw = 20 + 40;
    let rel = raw + s.len();
    let sym = rel + relocs.len() * 10;
    let mut o: Vec<u8> = Vec::new();
    o.extend_from_slice(&0x8664u16.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    put(&mut o, 0);
    put(&mut o, sym as u32);
    put(&mut o, 1);
    put(&mut o, 0);
    o.extend_from_slice(b".rsrc\0\0\0");
    put(&mut o, 0);
    put(&mut o, 0);
    put(&mut o, s.len() as u32);
    put(&mut o, raw as u32);
    put(&mut o, rel as u32);
    put(&mut o, 0);
    put(&mut o, relocs.len() as u32);
    put(&mut o, 0x4040_0040); // initialized data, readable, 8-byte aligned
    o.extend_from_slice(&s);
    for r in relocs {
        put(&mut o, r);
        put(&mut o, 0);
        o.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    o.extend_from_slice(b".rsrc\0\0\0");
    put(&mut o, 0);
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
    o.push(3);
    o.push(0);
    put(&mut o, 4);
    o
}

fn block(key: &str, text: bool, value_len: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 2];
    b.extend_from_slice(&value_len.to_le_bytes());
    b.extend_from_slice(&(text as u16).to_le_bytes());
    for c in key.encode_utf16().chain(Some(0)) {
        b.extend_from_slice(&c.to_le_bytes());
    }
    let pad = |b: &mut Vec<u8>| while b.len() % 4 != 0 { b.push(0) };
    pad(&mut b);
    b.extend_from_slice(value);
    for c in children {
        pad(&mut b);
        b.extend_from_slice(c);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn version_info() -> Vec<u8> {
    let num = |k: &str| env::var(k).unwrap().parse::<u32>().unwrap();
    let (a, b, c) = (num("CARGO_PKG_VERSION_MAJOR"), num("CARGO_PKG_VERSION_MINOR"), num("CARGO_PKG_VERSION_PATCH"));
    let version = format!("{a}.{b}.{c}.0");
    let mut fixed = Vec::new();
    for v in [0xFEEF04BD, 0x10000, a << 16 | b, c << 16, a << 16 | b, c << 16, 0x3F, 0, 0x40004, 1, 0, 0, 0] {
        fixed.extend_from_slice(&u32::to_le_bytes(v));
    }
    let string = |k: &str, v: &str| {
        let w: Vec<u8> = v.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect();
        block(k, true, (w.len() / 2) as u16, &w, &[])
    };
    let table = block("040904B0", true, 0, &[], &[
        string("CompanyName", "kxnzo1866"),
        string("FileDescription", "Mouse Battery Tray"),
        string("FileVersion", &version),
        string("LegalCopyright", "Copyright (c) 2026 kxnzo1866"),
        string("OriginalFilename", "MouseBatteryTray.exe"),
        string("ProductName", "Mouse Battery Tray"),
        string("ProductVersion", &version),
    ]);
    let strings = block("StringFileInfo", true, 0, &[], &[table]);
    let vars = block("VarFileInfo", true, 0, &[], &[block("Translation", false, 4, &[0x09, 0x04, 0xB0, 0x04], &[])]);
    block("VS_VERSION_INFO", false, 52, &fixed, &[strings, vars])
}
