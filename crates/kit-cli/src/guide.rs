//! `kit guide [cmd]`: panduan ringkas, maksimal 40 baris.

use kit_core::budget::Out;
use kit_core::error::KitError;

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn run(out: &mut Out, topic: Option<&str>) -> Result<(), KitError> {
    match topic {
        None => main_guide(out),
        Some("doctor") => {
            out.line("kit doctor [--json]");
            out.line("Inventory: kit version, os/arch, cwd write access, and versions of");
            out.line("git, rustc, cargo, gcc, g++, javac, java, python, node, go, php, nasm,");
            out.line("pandoc, soffice, rg. A '-' means not found. Max 20 lines.");
        }
        Some("guide") => {
            out.line("kit guide [cmd]");
            out.line("No argument: overview. With a command name: details for that command.");
        }
        Some(other) => {
            return Err(KitError::usage(format!(
                "unknown topic '{other}' (try: doctor, guide)"
            )));
        }
    }
    Ok(())
}

fn main_guide(out: &mut Out) {
    out.line(format!(
        "kit {VERSION}: student toolkit, output is budgeted (<=40 lines / 2 KB)."
    ));
    out.line("Overflow is written to .kit-out/<cmd>-<hash>.txt; use --full to print everything.");
    out.line("");
    out.line("Commands (available now):");
    out.line("  doctor [--json]   tool inventory (compilers, pandoc, soffice), write access");
    out.line("  guide [cmd]       this guide; `kit guide <cmd>` for one command");
    out.line("");
    out.line("Planned, built only when a real task needs them: peek, make, check, calc");
    out.line("");
    out.line("Global flags: --full  --json");
    out.line("Exit codes: 0 ok, 1 usage, 2 invalid input, 3 internal");
    out.line(
        "Rules: no network code; writes only in the working dir; no overwrite without --force",
    );
}
