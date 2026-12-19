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
        Some("make") => make_guide(out),
        Some("check") => check_guide(out),
        Some("net") => net_guide(out),
        Some("nb2pdf") => nb2pdf_guide(out),
        Some("calc") => calc_guide(out),
        Some(other) => {
            return Err(KitError::usage(format!(
                "unknown topic '{other}' (try: doctor, guide, peek, make, check, net, nb2pdf, calc)"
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
    out.line("  make <file.md>    Markdown -> .docx report (profile, TOC, captions, citations)");
    out.line("                    (see `kit guide make`)");
    out.line("  check <file>      docx or .md: refs, numbering, citations, placeholders, format");
    out.line("                    (exit 2 if findings; see `kit guide check`)");
    out.line("  net <capture>     pcap/pcapng/Wireshark CSV: packets, bytes, Mbps, conversations,");
    out.line("                    per-second mu-2sd anomalies (see `kit guide net`)");
    out.line(
        "  nb2pdf <file>     .ipynb -> PDF like a Colab print, but no code cut off (needs Chrome,",
    );
    out.line("                    Chromium or Edge; see `kit guide nb2pdf`)");
    out.line("");
    out.line("  calc [ns.fn ...]  stats subnet base modular fin score: small exact calculators");
    out.line("                    (`kit calc` lists them; see `kit guide calc`)");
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

fn make_guide(out: &mut Out) {
    out.line("kit make <file.md> [-o OUT.docx] [--profile NAME|FILE] [--sumber FILE] [--force]");
    out.line("Markdown -> .docx. Same input, same bytes. Never overwrites without --force.");
    out.line("Front matter: TOML between +++ lines: title author course date profile sumber");
    out.line("  [cover] = free fields shown on the cover page.");
    out.line("Syntax beyond CommonMark/GFM:");
    out.line("  table caption   line `: Title {#tab:id}` right under a table");
    out.line(
        "  figure          ![Title](img.png){#fig:id width=80%}  (PNG/JPEG, inside the folder)",
    );
    out.line("  heading attrs   # Title {#sec:id .unnumbered}");
    out.line("  cross-refs      @tab:id @fig:id @sec:id   (become Word REF fields)");
    out.line("  citations       [@key]  [@key, hal. 4]  [@a; @b]   keys from sumber.toml");
    out.line("  directives      <!-- pagebreak -->   <!-- pustaka --> (where the references go)");
    out.line(
        "sumber.toml: [key] tipe=buku|jurnal|web|laporan penulis=[..] tahun judul penerbit ..",
    );
    out.line("  APA (Indonesian): 'dan', 'dkk.', 't.t.'; 'Daftar Pustaka' added if cites exist.");
    out.line(
        "Profile (TOML, schema=1): page, font, para, headings, captions, table, sections, cover.",
    );
    out.line("  Default `umum`: A4, margins 4/3/3/3 cm, 12 pt, spacing 1.5. --profile FILE is");
    out.line("  relative to the cwd; `profile` in front matter is relative to the .md folder.");
    out.line(
        "Errors (exit 2, one line, nothing written): unresolved @ref, duplicate id, missing cite",
    );
    out.line("  key, bad image. Soft problems are `warn:` lines; `kit check` lists all of them.");
    out.line(
        "Limits: images <= 20 MB each, 100 MB total; no remote images; links http/https/mailto.",
    );
    out.line("TOC has no page numbers until Word updates fields (it asks once when opening).");
}

fn check_guide(out: &mut Out) {
    out.line("kit check <file.docx|file.md> [--profile NAME|FILE] [--sumber FILE] [--facts FILE]");
    out.line("Read-only. Exit 0 = clean, exit 2 = findings (or invalid input). --json for tools.");
    out.line("First line: `check NAME N finding(s) R1:2 R4:1`, then `RULE  location  message`.");
    out.line("Rules:");
    out.line("  R1  reference without target (REF field, 'Tabel 3' with no such caption, @id)");
    out.line("  R2  caption numbers with gaps or duplicates; duplicate ids (md)");
    out.line("  R3  citations vs reference list, both ways (md: sumber.toml; docx: APA text)");
    out.line("  R4  placeholders: TODO XXX FIXME lorem ipsum {{ }}");
    out.line("  R5  docx only, only with --profile: font, size, spacing, margins, page size");
    out.line("  R6  heading level jumps (1 -> 3)");
    out.line("  R7  figure/table without caption, caption without figure/table");
    out.line("  R8  empty table cells (merged cells and cover tables are skipped)");
    out.line("  R9  facts file: same number written two ways near a phrase");
    out.line("Locations: md `NAME.md:LINE`; docx `para N (sec X)` like `kit peek --find`.");
    out.line("facts.toml: schema=1, then [[fakta]] nama=.. nilai=\"Rp6.217.500\" dekat=\"regex\"");
    out.line("  Numbers of the same shape within 80 chars after `dekat` must equal `nilai`.");
    out.line("Everything before the first heading of a docx counts as cover and is not checked.");
}

fn net_guide(out: &mut Out) {
    out.line("kit net <file.pcapng|.pcap|.csv> [--local IP] [--window A-B] [--tz +7] [--minutes]");
    out.line("        [--top N] [--active MBPS] [--series FILE [--force]]");
    out.line("Read-only, one streaming pass, memory stays small (4.6 GB capture ~ 20-60 s).");
    out.line("pcap/pcapng: packets, bytes (original frame length), first/last time, drops");
    out.line("  (isb_ifdrop), ipv4/ipv6/arp, tcp/udp/icmp, conversations and endpoints");
    out.line("  (Ethernet, IPv4, IPv6, TCP, UDP), top talkers and ports, TCP flag counts.");
    out.line("--local IP adds tx/rx split, per-second direction and outgoing ACK-only counts.");
    out.line("Rate stats use 1 s bins from the first packet; seconds are 0-based.");
    out.line("  Default window = active phase (first..last second >= --active Mbps);");
    out.line("  mean, sd (population), cv, mu-2sd and the seconds below it.");
    out.line("--minutes: per-minute Mbps, packets/s, MB (MB = 10^6 B, last minute = real span).");
    out.line("CSV (Wireshark File > Export Packet Dissections > CSV): same rate/size stats,");
    out.line("  protocol column, address pairs; no MACs, ports or flags. A note appears when");
    out.line("  the last packet No. differs from the row count (filtered or partial export).");
    out.line("Not computed: Wireshark expert flags, TLS-vs-TCP byte split, latency, DNS.");
    out.line("Exit: 0 ok, 1 usage, 2 unreadable or invalid input.");
}

fn nb2pdf_guide(out: &mut Out) {
    out.line(
        "kit nb2pdf <file.ipynb> [-o out.pdf|out.html] [--title T] [--url U] [--stamp TEXT|now]",
    );
    out.line("          [--tz HOURS] [--chrome PATH] [--timeout SEC] [--force]");
    out.line("Colab's own print cuts long code lines at the right edge. This renders the same");
    out.line("look (Legal, cell cards, plain black code, header/footer, heading arrows) with");
    out.line("long lines wrapped, so every line of code and output is on the page.");
    out.line("The notebook becomes one HTML page, printed by an installed Chrome, Chromium or");
    out.line("Edge run as an external program (KIT_CHROME or --chrome overrides the search).");
    out.line("kit itself has no network code; scripts and network are blocked in the page.");
    out.line("-o x.html writes only the HTML (no browser needed). Output: <name>.pdf by default.");
    out.line("Header: --stamp (date text or `now` with --tz) and --title (default `<name>.ipynb -");
    out.line("  Colab`); footer: --url, then the page number n/N. All three are empty by default.");
    out.line("Fonts: Google Sans Text and Consolas if installed, else DM Sans and Anonymous Pro");
    out.line("  (sizes calibrated to the same text width), else Roboto/Arial: line breaks may");
    out.line(
        "  then differ from Colab's. The HTML is deterministic; the PDF carries Chrome's date.",
    );
    out.line(
        "Exit: 0 ok, 1 usage (no browser found, output exists), 2 bad notebook, 3 browser failed.",
    );
}

fn calc_guide(out: &mut Out) {
    out.line(
        "kit calc                 list namespaces   |   kit calc <ns>   usage of one namespace",
    );
    out.line("kit calc <ns.fn> <args>  run one function");
    out.line("Numbers: decimals with . or , ; no thousands separators (write 6217500).");
    out.line("Negative numbers are fine. Results use id-ID (1.234,5; Rp6.217.500; 16,8%).");
    out.line("Integers in base, subnet and modular output are plain digits.");
    out.line("stats    desc | corr, reg (two lists separated by a lone `/`)");
    out.line(
        "subnet   info 192.168.1.130/26 | vlsm 192.168.1.0/24 100 50 20 2 | split 10.0.0.0/24 26",
    );
    out.line("base     conv ff 16 2 | table 255 10 | twos 8 -10 | untwos 8 11110110");
    out.line("modular  gcd 48 18 | inv 3 11 | pow 4 13 497 | crt 2 3 3 5 2 7 | isprime | factor | totient");
    out.line("         (integers up to 64 bits)");
    out.line("fin      bep 10000000 50000 30000 | hpp 100 5000000 1000000 | margin 6000 8000 |");
    out.line(
        "         price 6000 30 markup | payback 1000 400 400 400 | npv 10 -1000 500 500 500 |",
    );
    out.line("         irr -1000 500 500 500 | roi 1000000 250000");
    out.line("score    wsum 0.2 3 0.3 4 0.5 2 | saw \"80 70; 60 90\" \"0.6 0.4\" \"b c\" |");
    out.line(
        "         ahp \"1 3 5; 1/3 1 2; 1/5 1/2 1\"   (matrix rows split by ;, cells by space)",
    );
    out.line(
        "Quartiles follow Excel QUARTILE.INC. --json prints machine values (no id-ID format).",
    );
    out.line("Exit: 0 ok, 1 usage, 2 invalid input. Pure Rust, no network, no files.");
}
