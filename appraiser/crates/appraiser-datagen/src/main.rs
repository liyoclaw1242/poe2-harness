use std::path::PathBuf;

const USAGE: &str = "usage: appraiser-datagen --pob <PathOfBuilding-PoE2 dir> --out <pack dir>";

fn main() {
    let mut pob: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pob" => pob = args.next().map(PathBuf::from),
            "--out" => out = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            other => {
                eprintln!("unknown argument '{other}'\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
    let (Some(pob), Some(out)) = (pob, out) else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    match appraiser_datagen::generate(&pob, &out) {
        Ok(r) => println!(
            "wrote {} stats, {} mods, {} bases, {} uniques to {}",
            r.stats,
            r.mods,
            r.bases,
            r.uniques,
            out.display()
        ),
        Err(e) => {
            eprintln!("datagen failed: {e}");
            std::process::exit(1);
        }
    }
}
