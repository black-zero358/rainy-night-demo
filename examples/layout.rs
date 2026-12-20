//! CPU-only scene snapshot consumed by tools/art/export.py.
fn main() -> std::io::Result<()> {
    use std::{
        env,
        fs::File,
        io::{BufWriter, Write},
    };
    let path = env::args_os().nth(1).expect("missing output path");
    let mut file = BufWriter::new(File::create(path)?);
    rainy_night::write_layout(&mut file, 3.60)?;
    file.flush()
}
