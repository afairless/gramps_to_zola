// Allow dead code during incremental development — types defined here are
// consumed by parser, index, and generator modules in subsequent steps.
#![allow(dead_code)]

mod error;
mod model;

fn main() -> anyhow::Result<()> {
    println!("Gramps to Zola CLI — under construction");
    Ok(())
}
