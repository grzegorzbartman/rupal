//! Errors of library discovery (the PHP exceptions of `Drupal\Core\Asset`).

/// An error of library discovery or asset resolution.
///
/// The messages are the PHP exception messages.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum AssetError {
    /// `InvalidLibraryFileException`: the YAML file does not parse.
    #[error("Invalid library definition in {file}: {message}")]
    InvalidLibraryFile {
        /// The file, relative to the app root.
        file: String,
        /// The YAML error.
        message: String,
    },
    /// `IncompleteLibraryDefinitionException`.
    #[error("Incomplete library definition for definition '{library}' in extension '{extension}'")]
    IncompleteLibraryDefinition {
        /// The library name.
        library: String,
        /// The extension.
        extension: String,
    },
    /// `\LogicException` for a `header` key that is not a boolean.
    #[error(
        "The 'header' key in the library definition '{library}' in extension '{extension}' is invalid: it must be a boolean."
    )]
    InvalidHeader {
        /// The library name.
        library: String,
        /// The extension.
        extension: String,
    },
    /// `LibraryDefinitionMissingLicenseException`.
    #[error(
        "Missing license information in library definition for definition '{library}' extension '{extension}': it has a remote, but no license."
    )]
    MissingLicense {
        /// The library name.
        library: String,
        /// The extension.
        extension: String,
    },
    /// `\UnexpectedValueException`: a JS file with a positive weight.
    #[error(
        "The {extension}/{library} library defines a positive weight for '{source_file}'. Only negative weights are allowed (but should be avoided). Instead of a positive weight, specify accurate dependencies for this library."
    )]
    PositiveJsWeight {
        /// The extension.
        extension: String,
        /// The library name.
        library: String,
        /// The file.
        source_file: String,
    },
    /// A CSS category that is not a `CSS_*` constant (PHP: undefined constant error).
    #[error("Invalid CSS category: {category}. See https://www.drupal.org/node/2274843.")]
    InvalidCssCategory {
        /// The category.
        category: String,
    },
    /// A CSS definition that `validateCssLibrary()` rejects (PHP: an
    /// `AssertionError`): 1 improper nesting, 2 files as a list, 3 missing
    /// file options.
    #[error("{}", css_definition_message(*.0))]
    InvalidCssDefinition(u8),
    /// A library value that is not an array.
    #[error("Invalid library definition '{library}' in extension '{extension}': {message}")]
    InvalidDefinition {
        /// The library name.
        library: String,
        /// The extension.
        extension: String,
        /// What is wrong.
        message: String,
    },
    /// `InvalidLibrariesOverrideSpecificationException`.
    #[error("{0}")]
    InvalidLibrariesOverride(String),
    /// `InvalidLibrariesExtendSpecificationException`.
    #[error("{0}")]
    InvalidLibrariesExtend(String),
    /// Overrides or extends that refer to each other in a loop (PHP recurses forever).
    #[error(
        "Library definitions of extension '{0}' depend on themselves through libraries-override or libraries-extend"
    )]
    Recursion(String),
}

fn css_definition_message(code: u8) -> &'static str {
    match code {
        3 => {
            "CSS file options must be an array. Use {} when no options are needed. See https://www.drupal.org/node/2274843."
        }
        2 => {
            "CSS files should be specified as key/value pairs, where the values are configuration options. See https://www.drupal.org/node/2274843."
        }
        _ => "CSS must be nested under a category. See https://www.drupal.org/node/2274843.",
    }
}

impl AssetError {
    /// The class of the PHP exception (or error) for the same failure.
    pub fn php_class(&self) -> &'static str {
        match self {
            Self::InvalidLibraryFile { .. } => {
                r"Drupal\Core\Asset\Exception\InvalidLibraryFileException"
            }
            Self::IncompleteLibraryDefinition { .. } => {
                r"Drupal\Core\Asset\Exception\IncompleteLibraryDefinitionException"
            }
            Self::InvalidHeader { .. } => "LogicException",
            Self::MissingLicense { .. } => {
                r"Drupal\Core\Asset\Exception\LibraryDefinitionMissingLicenseException"
            }
            Self::PositiveJsWeight { .. } => "UnexpectedValueException",
            Self::InvalidCssCategory { .. } | Self::InvalidCssDefinition(_) => "AssertionError",
            Self::InvalidDefinition { .. } | Self::Recursion(_) => "Error",
            Self::InvalidLibrariesOverride(_) => {
                r"Drupal\Core\Asset\Exception\InvalidLibrariesOverrideSpecificationException"
            }
            Self::InvalidLibrariesExtend(_) => {
                r"Drupal\Core\Asset\Exception\InvalidLibrariesExtendSpecificationException"
            }
        }
    }
}
