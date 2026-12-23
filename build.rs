use std::{env, fs, path::PathBuf};

fn put(b: &mut [u8], at: usize, v: usize) {
    b[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
}
fn append(b: &mut Vec<u8>, v: usize) {
    b.extend((v as u32).to_le_bytes());
}

// Emit one x64 COFF .rsrc section so both Windows linkers can embed the ICO
// without requiring rc.exe or windres on the build machine.
fn main() {
    println!("cargo:rerun-if-changed=RustPaste.ico");
    assert_eq!(env::var("CARGO_CFG_TARGET_ARCH").unwrap(), "x86_64");
    let ico = include_bytes!("RustPaste.ico");
    let mut group = ico[..6].to_vec();
    let mut images = Vec::new();
    for i in 0..u16::from_le_bytes([ico[4], ico[5]]) {
        let p = 6 + 16 * i as usize;
        group.extend(&ico[p..p + 12]);
        group.extend((i + 1).to_le_bytes());
        let size = u32::from_le_bytes(ico[p + 8..p + 12].try_into().unwrap()) as usize;
        let start = u32::from_le_bytes(ico[p + 12..p + 16].try_into().unwrap()) as usize;
        images.push(&ico[start..start + size]);
    }
    // Root -> RT_ICON / RT_GROUP_ICON -> resource ID -> neutral language.
    let n = images.len();
    images.push(&group);
    let mut section = vec![0u8; 32];
    put(&mut section, 12, 2 << 16);
    let mut leaves = Vec::new();
    for (root, kind, count) in [(16, 3, n), (24, 14, 1)] {
        let dir = section.len();
        put(&mut section, root, kind);
        put(&mut section, root + 4, 0x80000000 | dir);
        section.resize(dir + 16 + 8 * count, 0);
        put(&mut section, dir + 12, count << 16);
        for i in 0..count {
            let sub = section.len();
            put(&mut section, dir + 16 + i * 8, i + 1);
            put(&mut section, dir + 20 + i * 8, 0x80000000 | sub);
            section.resize(sub + 24, 0);
            put(&mut section, sub + 12, 1 << 16);
            leaves.push(sub + 20);
        }
    }
    let mut reloc = Vec::new();
    for (entry, data) in leaves.into_iter().zip(images) {
        let offset = section.len();
        put(&mut section, entry, offset);
        append(&mut section, offset + 16);
        append(&mut section, data.len());
        section.extend([0u8; 8]);
        section.extend(data);
        while section.len() % 4 != 0 {
            section.push(0)
        }
        append(&mut reloc, offset);
        append(&mut reloc, 0);
        reloc.extend(3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    let mut obj = vec![0u8; 60];
    put(&mut obj, 0, 0x18664);
    put(&mut obj, 8, 60 + section.len() + reloc.len());
    put(&mut obj, 12, 1);
    obj[20..25].copy_from_slice(b".rsrc");
    put(&mut obj, 36, section.len());
    put(&mut obj, 40, 60);
    put(&mut obj, 44, 60 + section.len());
    put(&mut obj, 52, n + 1);
    put(&mut obj, 56, 0x40300040);
    obj.extend(section);
    obj.extend(reloc);
    obj.extend(b".rsrc\0\0\0");
    append(&mut obj, 0);
    obj.extend([1, 0, 0, 0, 3, 0]);
    append(&mut obj, 4);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.obj");
    fs::write(&path, obj).unwrap();
    println!("cargo:rustc-link-arg={}", path.display());
}
