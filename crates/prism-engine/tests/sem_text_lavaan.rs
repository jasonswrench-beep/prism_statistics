//! The model text the R script export writes (`sem::syntax::for_r`), read by every parser lavaan has: models made to be
//! read as calls run nothing, and ordinary ones mean what they meant as typed. Needs R with lavaan: PRISM_RSCRIPT, or
//! Rscript on the path, or R in its usual Windows folder. Without it the test says so and passes, unless PRISM_REQUIRE_R
//! is set.

use std::path::{Path, PathBuf};
use std::process::Command;

use prism_engine::analysis::sem::syntax;

fn rscript() -> Option<PathBuf> {
    let runs = |p: &Path| Command::new(p).args(["-e", "quit(status = !requireNamespace('lavaan', quietly = TRUE))"]).output().is_ok_and(|o| o.status.success());
    let mut tries: Vec<PathBuf> = std::env::var_os("PRISM_RSCRIPT").map(PathBuf::from).into_iter().collect();
    tries.push("Rscript".into());
    let mut installed: Vec<PathBuf> = std::fs::read_dir("C:/Program Files/R").into_iter().flatten().flatten().map(|d| d.path().join("bin/Rscript.exe")).collect();
    installed.sort();
    tries.extend(installed.into_iter().rev());
    tries.into_iter().find(|p| runs(p))
}

/// Found by the security review of 2026-11-25: as typed, lavaan's newer parsers print "marker" for each.
const FOUND: &[&str] = &[
    "y ~ a*x + efa*w + writeLines\n(marker)*k == q\nw ~ marker*u + k*v + q*s",
    "y ~ a*x + efa*w + writeLines\n(marker)*1 == q\nw ~ marker*u + k*v + q*s",
];

const ORDINARY: &[&str] = &[
    "visual =~ x1 + x2 + x3\ntextual =~ x4 + x5 + x6\nspeed =~ x7 + x8 + x9",
    "# a model\nvisual =~ x1 + a*x2 +\n  NA*x3 ; textual =~ x4\n+ x5 # more\ny ~ start(0.3)*x1 + 1\nx1 ~~ 0.5*x2",
    "x4 ~ a*x1 + x2\nx9 ~ b*x4 + c*x1\nx5 ~ x2\nab := a*b\ntotal := c + a*b - (a - b)^2/2\nroot := sqrt(abs(a)) + exp(-b)",
    "f =~ NA*x1 + x2 + x3\nf ~~ 1*f",
    "f =~ x1 + a*x2 + a*x3\na == 0.8",
    "f =~ x1 + a*x2 + b*x3\n(a) == b",
    "f =~ x1 + c(a, b)*x2 + c(1, NA)*x3\nx1 ~ c(0.5, -0.5)*1",
    "i =~ 1*t1 + 1*t2 + 1*t3\ns =~ 0*t1 + 1*t2 + 2.5*t3\ni + s ~ x",
    "level: 1\n  fw =~ y1 + y2 + y3\nlevel: 2\n  fb =~ y1 + y2 + y3",
];

/// Models this program's reader accepts and lavaan's parsers may read as calls; nothing here is trusted to be refused.
fn hostile() -> Vec<String> {
    let mut out: Vec<String> = [
        "y ~ hacked*z\nf =~ a*x1 + efa*print\n(hacked)*a == a",
        "y ~ hacked*z\nf =~ a*x1 + efa*print;(hacked)*a == a",
        "y ~ hacked*z\nf =~ a*x1 + Efa*print\n(hacked)*a == a",
        "y ~ hacked*z\nf =~ a*x1 + b*print\n(hacked)*a == a",
        "y ~ hacked*z\nf =~ a*x1 + b*mark\n-(hacked)*a == a",
        "y ~ hacked*z + b*print\nb == (hacked)",
        "y ~ hacked*z\nx := hacked\n(x) == hacked",
        "y ~ a*mark + # \"\n b*x # \" ; z := mark(a)",
        // efa as a label, as a variable, after a semicolon, and in a defined parameter; then a parenthesis.
        "y ~ hacked*z + a*x\nf =~ efa*x1 + a*print\n(hacked)*a == a",
        "y ~ hacked*z + a*x\nf =~ x1 + efa + a*print\n(hacked)*a == a",
        "y ~ hacked*z + a*x; f =~ a*efa + a*print; (hacked)*a == a",
        "y ~ hacked*z + a*x + efa*print\nd := efa + a\n(hacked)*a == a",
    ]
    .map(String::from)
    .into();
    // Statements put together at random from pieces that mean something to one reader or the other.
    let mut seed: u64 = 20_261_125;
    let mut pick = |of: &[&str]| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        of[(seed >> 33) as usize % of.len()].to_string()
    };
    let names = ["print", "mark", "hacked", "efa", "EFA", "a", "x1", "start", "label", "c", "t", "level", "group", "equal", "rv", "prior", "e", "x.1", "lower"];
    while out.len() < 400 {
        let mut m = String::from("y ~ hacked*z + a*print + c*mark");
        for _ in 0..3 {
            m += &pick(&["\n", ";", "\n\n", " # x\n", " ! \"\n", ";\n", " +\n"]);
            let term = |pick: &mut dyn FnMut(&[&str]) -> String| match pick(&["n", "m", "s", "c", "v"]).as_str() {
                "n" => format!("{}*{}", pick(&["0.5", "-1", "NA", "1"]), pick(&names)),
                "m" => format!("{}*{}", pick(&names), pick(&names)),
                "s" => format!("start(0.5)*{}", pick(&names)),
                "c" => format!("c({}, {})*{}", pick(&names), pick(&names), pick(&names)),
                _ => pick(&names),
            };
            match pick(&["relation", "relation", "equal", "defined"]).as_str() {
                "relation" => m += &format!("{} {} {} + {}", pick(&names), pick(&["=~", "~", "~~", "<~"]), term(&mut pick), term(&mut pick)),
                "equal" => m += &format!("{}hacked{}{} == {}", pick(&["(", "-(", "((", "sqrt("]), pick(&[")", "))", ") + 1"]), pick(&["", "*a", "*c"]), pick(&["a", "c", "(a)", "0.5", "-a"])),
                _ => m += &format!("{} := {}", pick(&names), pick(&["hacked", "(hacked)", "-hacked*a", "exp(hacked) + a", "a/(c - hacked)"])),
            }
        }
        if syntax::parse(&m).is_ok() {
            out.push(m);
        }
    }
    out
}

#[test]
fn lavaan_runs_nothing_from_a_written_model() {
    let Some(r) = rscript() else {
        assert!(std::env::var_os("PRISM_REQUIRE_R").is_none(), "R with lavaan was not found");
        eprintln!("skipped: R with lavaan was not found (PRISM_RSCRIPT)");
        return;
    };
    let dir = std::env::temp_dir().join(format!("prism-sem-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: String, text: &str| std::fs::write(dir.join(name), format!("{text}\n")).unwrap();
    // As typed, lavaan's newer parsers run the call in this one.
    write("control_1.txt".into(), "f =~ a*x1 + efa*print\n(hacked)*a == a");
    for (i, m) in FOUND.iter().enumerate() {
        write(format!("control_found_{i}.txt"), m);
        assert!(syntax::for_r(m).is_err(), "{m}");
        // The same without the one name is written, and goes to lavaan with the rest.
        write(format!("hostile_found_{i}.txt"), &syntax::for_r(&m.replace("efa", "e")).unwrap());
    }
    for (i, m) in ORDINARY.iter().enumerate() {
        write(format!("same_{i}_a.txt"), m);
        write(format!("same_{i}_b.txt"), &syntax::for_r(m).unwrap());
    }
    let hostile = hostile();
    let mut written = 0;
    for (i, m) in hostile.iter().enumerate() {
        if let Ok(text) = syntax::for_r(m) {
            written += 1;
            write(format!("hostile_{i}.txt"), &text);
        }
    }
    assert!(written >= 40, "only {written} of {} hostile models were written at all", hostile.len());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference/check_sem_text.R");
    let out = Command::new(r).arg(script).arg(&dir).output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    println!("{written} of {} hostile models written\n{said}", hostile.len());
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).lines().last() == Some("ok"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}
