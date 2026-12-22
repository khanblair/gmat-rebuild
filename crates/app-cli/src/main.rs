#![forbid(unsafe_code)]

use anyhow::{Result, bail};

fn run<I>(args: I) -> Result<Option<String>>
where
    I: IntoIterator<Item = String>,
{
    let args: Vec<String> = args.into_iter().collect();

    match args.as_slice() {
        [] => Ok(None),
        [argument] if argument == "--version" => Ok(Some(format!(
            "{} {}",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        ))),
        [argument] => bail!("unknown argument: {argument}"),
        _ => bail!("unknown arguments: {}", args.join(" ")),
    }
}

fn main() {
    match run(std::env::args().skip(1)) {
        Ok(Some(output)) => println!("{output}"),
        Ok(None) => {}
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn version_prints_name_and_version() {
        let output = run([String::from("--version")]).expect("--version should work");

        assert_eq!(output.as_deref(), Some("app-cli 0.1.0"));
    }

    #[test]
    fn unknown_argument_returns_an_error() {
        let error = run([String::from("--unknown")]).expect_err("unknown arguments must fail");

        assert!(error.to_string().contains("unknown argument: --unknown"));
    }
}
