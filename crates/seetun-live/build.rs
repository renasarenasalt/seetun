fn main() {
    // The tray icon is read from the executable's resources (id 1).
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/tray.ico")
        .compile()
        .expect("the program icon could not be embedded");
}
