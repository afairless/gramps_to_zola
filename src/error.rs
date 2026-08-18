/// Structured error types for the Gramps-to-Zola pipeline.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("XML parse error at {location}: {message}")]
    XmlParse { location: String, message: String },

    #[error("Missing required field '{field}' on {object_type} '{gramps_id}'")]
    /// Missing required field on an object during XML parsing.
    #[allow(dead_code)]
    MissingField {
        object_type: String,
        gramps_id: String,
        field: &'static str,
    },

    #[error("Output directory '{path}' already exists and is non-empty. Use --force to overwrite.")]
    OutputDirExists { path: String },

    #[error(
        "zola binary not found on $PATH. Install zola (https://www.getzola.org) and ensure it is available."
    )]
    #[allow(dead_code)] // constructed once `zola init` scaffolding lands
    ZolaBinaryNotFound,

    #[error("{0}")]
    Other(String),
}

impl From<quick_xml::Error> for Error {
    fn from(err: quick_xml::Error) -> Self {
        Error::XmlParse {
            location: String::from("<unknown>"),
            message: err.to_string(),
        }
    }
}
