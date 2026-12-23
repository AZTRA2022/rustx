//! Transpile one page and print the first error with the lines around
//! it, in the text the error counts in.
fn main() {
    let path = std::env::args().nth(1).expect("a page");
    let source = std::fs::read_to_string(&path).expect("readable");
    match rustx_compiler::transpile::transpile(&source) {
        Ok(_) => println!("ok"),
        Err(e) => println!("{e:?}"),
    }
}
