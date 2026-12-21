// Developer tool: print an APK's resource table entries and a binary XML file.
use kite_core::runtime::resources;
use std::io::Read;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&data[..])).unwrap();
    let mut raw = vec![];
    z.by_name("resources.arsc").unwrap().read_to_end(&mut raw).unwrap();
    let t = resources::table(&raw).unwrap();
    let names = resources::names(&raw).unwrap_or_default();
    match a.get(2).map(String::as_str) {
        Some("ids") => {
            let mut v: Vec<_> = names.iter().collect();
            v.sort_by_key(|x| x.1);
            for (n, id) in v {
                println!("{id:08x} {n} = {:?}", t.get(id));
            }
        }
        Some(path) => {
            let mut b = vec![];
            z.by_name(path).unwrap().read_to_end(&mut b).unwrap();
            for tag in resources::xml(&b).unwrap() {
                println!("{}{} {:?}", "  ".repeat(tag.0), tag.1, tag.2);
            }
        }
        None => (),
    }
}
