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
        Some("peek") => peek_guide(out),
        Some(other) => {
            return Err(KitError::usage(format!(
                "unknown topic '{other}' (try: doctor, guide, peek)"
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
    out.line("  peek <path>       summary of pdf docx xlsx csv pptx ipynb zip or a folder");
    out.line("                    (--find Q, --page N, --section ID; see `kit guide peek`)");
    out.line("");
    out.line("Planned, built only when a real task needs them: make, check, calc");
    out.line("");
    out.line("Global flags: --full  --json");
    out.line("Exit codes: 0 ok, 1 usage, 2 invalid input, 3 internal");
    out.line(
        "Rules: no network code; writes only in the working dir; no overwrite without --force",
    );
}

fn peek_guide(out: &mut Out) {
    out.line("kit peek <path> [--find Q [--re]] [--page N[-M]] [--section ID]");
    out.line("Summary by type, never more than 40 lines / 2 KB (overflow -> .kit-out/).");
    out.line("Summary shows:");
    out.line("  pdf    pages, text or scan, headings with page, first line of each page");
    out.line("  docx   heading tree with ids, tables/images/footnotes, font, margins, spacing");
    out.line("  xlsx   sheets; per column: name, type, % empty, min/max/avg or top values; 3 rows");
    out.line("  csv    like xlsx (delimiter detected: , ; tab |)");
    out.line("  pptx   slide titles with text/image counts");
    out.line("  ipynb  kernel, cells (type + first line), which have output");
    out.line("  zip    tree (2 levels), languages + LOC, manifests, entry points, README line");
    out.line("  dir    same as zip (skips .git, node_modules, target; symlinks not followed)");
    out.line("Slices (use one at a time):");
    out.line("  --find Q       case-insensitive, max 5 hits with location + snippet; --re = regex");
    out.line("  --page N[-M]   pdf pages or pptx slides: text only");
    out.line("  --section ID   docx: heading id from the summary (1, 1.2)");
    out.line("                 xlsx/csv: SHEET, SHEET:10-20, 10-20 (rows), #2 = sheet number");
    out.line("                 ipynb: cell number; zip/dir: file path (head) or folder (listing)");
    out.line("Locations in hits: p3:12 (pdf page:line), s2:1 (slide), c4:2 (cell:line),");
    out.line("  para 14 (sec 2.1) (docx), Sheet1!B7 (xlsx), C12 (csv), path:line (zip/dir)");
    out.line("Limits: file <= 256 MB; xlsx/csv stats from first 200000 rows; no OCR.");
    out.line(
        "Exit 2: invalid or unsupported input, encrypted pdf. Unsafe zip paths: ignored + warn.",
    );
}
