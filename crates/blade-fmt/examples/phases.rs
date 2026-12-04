use std::time::Instant;
fn walk(d: &std::path::Path, out: &mut Vec<String>) {
    for e in std::fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.to_string_lossy().ends_with(".blade.php") {
            out.push(std::fs::read_to_string(&p).unwrap());
        }
    }
}
fn main() {
    let mut texts = Vec::new();
    walk(std::path::Path::new("corpus/files"), &mut texts);
    let t = Instant::now();
    for x in &texts {
        let _ = blade_syntax::parse(x).syntax();
    }
    println!("parse x1: {:?}", t.elapsed());
    let t = Instant::now();
    for x in &texts {
        let _ = blade_fmt::equivalent(x, x);
    }
    println!("equivalent(a,a): {:?}", t.elapsed());
    let t = Instant::now();
    for x in &texts {
        let _ = blade_fmt::format(x, &blade_fmt::Options::default());
    }
    println!("format: {:?}", t.elapsed());
}
