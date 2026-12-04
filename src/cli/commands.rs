use clap::{Arg, ArgAction, Command};

/// Builds the top-level CLI command and its subcommands.
pub fn build_cli() -> Command {
    Command::new("devinit")
        .version(env!("CARGO_PKG_VERSION"))
        .author("GorkiyChocolate")
        .about("Declarative infrastructure configuration tool")
        .arg_required_else_help(true)
        .subcommand(build_compile_cli())
        .subcommand(build_check_cli())
        .subcommand(build_list_cli())
        .subcommand(build_add_cli())
        .subcommand(build_get_cli())
        .subcommand(build_download_cli())
}

/// Builds the infrastructure generation command.
fn build_compile_cli() -> Command {
    Command::new("compile")
        .about("Validate and generate infrastructure configurations")
        .arg(
            Arg::new("file")
                .short('f')
                .long("file")
                .help("Input YAML configuration file")
                .value_name("PATH")
                .default_value("compile.yaml")
                .value_parser(clap::value_parser!(std::path::PathBuf)),
        )
        .arg(
            Arg::new("force")
                .long("force")
                .help("Allow overwriting existing output files")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("dry_run")
                .long("dry-run")
                .help("Preview generated files without writing anything")
                .action(ArgAction::SetTrue),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .help("Output compilation results as JSON")
                .action(ArgAction::SetTrue),
        )
}

/// Builds the configuration validation command.
fn build_check_cli() -> Command {
    Command::new("check")
        .about("Validate infrastructure configuration without generating files")
        .arg(
            Arg::new("file")
                .short('f')
                .long("file")
                .help("Input YAML configuration file")
                .value_name("PATH")
                .default_value("compile.yaml")
                .value_parser(clap::value_parser!(std::path::PathBuf)),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .help("Output validation results as JSON")
                .action(ArgAction::SetTrue),
        )
}

/// Builds the service registry listing command.
fn build_list_cli() -> Command {
    Command::new("list")
        .about("List available built-in service recipes")
        .arg(
            Arg::new("json")
                .long("json")
                .help("Output results as JSON")
                .action(ArgAction::SetTrue),
        )
}

/// Builds the service caching command.
fn build_add_cli() -> Command {
    Command::new("add")
        .about("Cache a service recipe locally")
        .arg(
            Arg::new("service")
                .help("Service recipe name")
                .value_name("SERVICE")
                .required(true)
                .value_parser(clap::value_parser!(String))
                .index(1),
        )
        .arg(
            Arg::new("version")
                .short('v')
                .long("version")
                .help("Specific service recipe version")
                .value_name("VERSION"),
        )
}

/// Builds the remote configuration retrieval command.
fn build_get_cli() -> Command {
    Command::new("get")
        .about("Retrieve and cache shared configurations (experimental)")
        .arg(
            Arg::new("service_url")
                .help("Configuration name")
                .value_name("CONFIG")
                .required(true)
                .index(1),
        )
}

/// Builds the infrastructure dependency download command.
fn build_download_cli() -> Command {
    Command::new("download")
        .about("Download a Docker image or CLI tool from a verified official source")
        .arg(
            Arg::new("service")
                .help("Service or CLI tool to download")
                .value_name("NAME")
                .required(true)
                .index(1)
                .value_parser(clap::value_parser!(String)),
        )
}
