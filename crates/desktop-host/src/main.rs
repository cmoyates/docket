#[expect(
    clippy::print_stdout,
    reason = "placeholder entry point until the host UI exists"
)]
fn main() {
    println!("{}", docket_desktop_host::banner());
}
