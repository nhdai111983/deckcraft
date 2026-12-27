//! NexusOffice: presentations with macros (`.pptm`, `.potm`, `.ppsm`). The macro project
//! (`ppt/vbaProject.bin`) is carried from file to file as it is: never read, never run.

use crate::PptxError;

const PROJECT: &str = "ppt/vbaProject.bin";
const PROJECT_REL: &str = "http://schemas.microsoft.com/office/2006/relationships/vbaProject";
const PROJECT_TYPE: &str = "application/vnd.ms-office.vbaProject";
/// Largest macro project carried.
const MAX_PROJECT: u64 = 64 << 20;

/// The macro-free type a macro file is otherwise the same as.
pub fn without_macros(ext: &str) -> Option<&'static str> {
    match ext {
        "pptm" => Some("pptx"),
        "potm" => Some("potx"),
        "ppsm" => Some("ppsx"),
        _ => None,
    }
}

/// The macro project of the presentation file `bytes`, if it has one.
pub fn read(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut pkg = craft_opc::LazyPackage::open(bytes, &craft_pptx::LIMITS).ok()?;
    let main = pkg.rels("").ok()?.first("officeDocument").map(|r| r.target.clone())?;
    let part = pkg.rels(&main).ok()?.first("vbaProject").map(|r| r.target.clone())?;
    pkg.read_limited(&part, MAX_PROJECT).ok().flatten().map(|b| b.to_vec())
}

fn failed(e: impl std::fmt::Display) -> PptxError {
    PptxError::Write(e.to_string())
}

/// `bytes`, a file just written as [`without_macros`] of `ext`, as `ext` with `project` in it.
pub fn write(bytes: &[u8], ext: &str, project: Option<&[u8]>) -> Result<Vec<u8>, PptxError> {
    let (plain, with) = match ext {
        "pptm" => ("openxmlformats-officedocument.presentationml.presentation.main+xml", "ms-powerpoint.presentation.macroEnabled.main+xml"),
        "potm" => ("openxmlformats-officedocument.presentationml.template.main+xml", "ms-powerpoint.template.macroEnabled.main+xml"),
        "ppsm" => ("openxmlformats-officedocument.presentationml.slideshow.main+xml", "ms-powerpoint.slideshow.macroEnabled.main+xml"),
        _ => return Ok(bytes.to_vec()),
    };
    let pkg = craft_opc::Package::open(bytes, &craft_pptx::LIMITS).map_err(failed)?;
    let mut parts: Vec<(String, Vec<u8>)> = vec![];
    for name in pkg.names().filter(|n| *n != PROJECT) {
        let data = pkg.get(name).unwrap_or_default();
        let changed = |end: &str, add: String| String::from_utf8_lossy(data).replace(end, &format!("{add}{end}"));
        let data = match name {
            "[Content_Types].xml" => {
                let add = project.map(|_| format!("<Override PartName=\"/{PROJECT}\" ContentType=\"{PROJECT_TYPE}\"/>"));
                changed("</Types>", add.unwrap_or_default()).replace(plain, with).into_bytes()
            }
            "ppt/_rels/presentation.xml.rels" if project.is_some() => {
                let add = format!("<Relationship Id=\"rIdVbaProject\" Type=\"{PROJECT_REL}\" Target=\"vbaProject.bin\"/>");
                changed("</Relationships>", add).into_bytes()
            }
            _ => data.to_vec(),
        };
        parts.push((name.to_string(), data));
    }
    parts.extend(project.map(|p| (PROJECT.to_string(), p.to_vec())));
    craft_opc::zip_entries(&parts).map_err(failed)
}
