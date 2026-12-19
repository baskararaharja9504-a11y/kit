//! `kit calc [ns.fn] [args...]`: argumen CLI; logika ada di crate `kit-calc`.

use clap::Args as ClapArgs;
use kit_calc::{catalog, run as calc_run, CalcError};
use kit_core::error::KitError;
use serde_json::{json, Value};

#[derive(ClapArgs)]
pub struct Args {
    /// Function (stats.desc, subnet.info, ...) or a namespace; omit to list everything
    pub func: Option<String>,
    /// Arguments of the function (negative numbers allowed; `/` separates two lists)
    #[arg(allow_negative_numbers = true)]
    pub args: Vec<String>,
}

pub struct Report {
    pub lines: Vec<String>,
    pub json: Value,
}

fn map(e: CalcError) -> KitError {
    match e {
        CalcError::Usage(m) => KitError::usage(m),
        CalcError::Input(m) => KitError::input(m),
    }
}

pub fn run(a: &Args) -> Result<Report, KitError> {
    match a.func.as_deref() {
        None => {
            let lines = catalog(None).map_err(map)?;
            Ok(Report {
                json: json!({ "catalog": lines }),
                lines,
            })
        }
        Some(f) if !f.contains('.') => {
            let lines = catalog(Some(f)).map_err(map)?;
            Ok(Report {
                json: json!({ "catalog": lines }),
                lines,
            })
        }
        Some(f) => {
            let r = calc_run(f, &a.args).map_err(map)?;
            Ok(Report {
                lines: r.lines,
                json: r.json,
            })
        }
    }
}
