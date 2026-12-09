// No console window behind the app on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() -> logisim_ui::ExitCode {
    let mut options = logisim_ui::Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            options.screenshot = args.next();
        } else if a == "--open" {
            options.open = args.next();
        } else if a == "--demo" {
            options.demo = true;
        } else if a == "--export-png" {
            // Headless: logisim --export-png in.circ out.png
            let (Some(input), Some(output)) = (args.next(), args.next()) else {
                eprintln!("usage: --export-png in.circ out.png [circuit]");
                return logisim_ui::ExitCode::FAILURE;
            };
            return match export_png(&input, &output, args.next().as_deref()) {
                Ok(()) => logisim_ui::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("export failed: {e}");
                    logisim_ui::ExitCode::FAILURE
                }
            };
        }
    }
    logisim_ui::run(options)
}

fn export_png(input: &str, output: &str, name: Option<&str>) -> Result<(), String> {
    let project = logisim_core::file::read_file(std::path::Path::new(input))?;
    let circuit = project
        .circuits
        .iter()
        .find(|c| c.name == name.unwrap_or(&project.main))
        .or(project.circuits.first())
        .ok_or("no circuit")?;
    let mut sim = logisim_core::sim::Simulation::new();
    let lib = project.all_circuits();
    sim.propagate_lib(circuit, &lib);
    logisim_gfx::render::render_circuit_png(circuit, &sim, output)
}
