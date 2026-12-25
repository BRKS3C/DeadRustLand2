fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/test_panel.slint", config)
        .expect("la interfaz de Slint no compila");
}
