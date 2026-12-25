use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let style = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", style)?;
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set(
            "ProductName",
            if cfg!(feature = "preview") {
                "Tether Preview"
            } else {
                "Tether"
            },
        )
        .compile()?;
    Ok(())
}
