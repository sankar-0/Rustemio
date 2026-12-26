//! Minimal `dlltool` replacement: rustc only needs `-d def -D dll -l lib -m machine`.
use implib::{Flavor, ImportLibrary, MachineType};
use std::{env, fs, hash::{DefaultHasher, Hash, Hasher}, io::Cursor};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let get = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).cloned();
    let mut def = fs::read_to_string(get("-d").ok_or("missing -d")?)?;
    if !def.lines().any(|l| l.trim_start().starts_with("LIBRARY")) {
        def = format!("LIBRARY \"{}\"\n{def}", get("-D").ok_or("missing -D")?);
    }
    // Several crates import from the same DLL. Without a distinct id their tables get merged by the
    // linker with a terminator in the middle, and everything after it stays unresolved.
    let mut h = DefaultHasher::new();
    (&def, get("-l")).hash(&mut h);
    let mut out = Cursor::new(Vec::new());
    ImportLibrary::new(&def, MachineType::AMD64, Flavor::Gnu)?.with_gnu_import_id(h.finish() as u128).write_to(&mut out)?;
    fs::write(get("-l").ok_or("missing -l")?, out.into_inner())?;
    Ok(())
}
