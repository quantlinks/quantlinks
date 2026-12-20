//! Locale metadata, directionality, ICU4X canonical normalization and
//! locale-aware collation for the control-plane UI.

use core::cmp::Ordering;
use core::fmt;
use core::str::FromStr;

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorPreferences};
use icu_locale_core::Locale;
use icu_normalizer::ComposingNormalizer;

/// Launch locales plus the pseudo-locale.
pub const ALL_LOCALES: [&str; 6] = ["en", "fr", "zh-CN", "ar", "es", "pseudo"];

/// Text direction for a locale.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    /// Left-to-right.
    Ltr,
    /// Right-to-left with bidi isolation.
    Rtl,
}

impl TextDirection {
    /// Returns the HTML direction attribute value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

/// CJK line-breaking policy selected per locale.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineBreakMode {
    /// Normal Unicode line breaking.
    Normal,
    /// Strict CJK line breaking without splitting prohibited sequences.
    CjkStrict,
}

impl LineBreakMode {
    /// Returns the CSS policy key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::CjkStrict => "cjk-strict",
        }
    }
}

/// Static metadata for a shipped UI locale.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocaleDescriptor {
    /// BCP 47 locale identifier or `pseudo`.
    pub id: &'static str,
    /// Fluent message key for the locale name.
    pub label_key: &'static str,
    /// Text direction.
    pub direction: TextDirection,
    /// Line-breaking policy.
    pub line_break: LineBreakMode,
    /// Locale passed to `ECMAScript` `Intl` formatters.
    pub intl_locale: &'static str,
    /// Whether human-language strings were machine-generated.
    pub machine_generated: bool,
}

/// Shipped locale descriptors in navigation order.
pub const LOCALE_DESCRIPTORS: [LocaleDescriptor; 6] = [
    LocaleDescriptor {
        id: "en",
        label_key: "locale-en",
        direction: TextDirection::Ltr,
        line_break: LineBreakMode::Normal,
        intl_locale: "en",
        machine_generated: false,
    },
    LocaleDescriptor {
        id: "fr",
        label_key: "locale-fr",
        direction: TextDirection::Ltr,
        line_break: LineBreakMode::Normal,
        intl_locale: "fr",
        machine_generated: true,
    },
    LocaleDescriptor {
        id: "zh-CN",
        label_key: "locale-zh-CN",
        direction: TextDirection::Ltr,
        line_break: LineBreakMode::CjkStrict,
        intl_locale: "zh-CN",
        machine_generated: true,
    },
    LocaleDescriptor {
        id: "ar",
        label_key: "locale-ar",
        direction: TextDirection::Rtl,
        line_break: LineBreakMode::Normal,
        intl_locale: "ar",
        machine_generated: true,
    },
    LocaleDescriptor {
        id: "es",
        label_key: "locale-es",
        direction: TextDirection::Ltr,
        line_break: LineBreakMode::Normal,
        intl_locale: "es",
        machine_generated: true,
    },
    LocaleDescriptor {
        id: "pseudo",
        label_key: "locale-pseudo",
        direction: TextDirection::Ltr,
        line_break: LineBreakMode::Normal,
        intl_locale: "en",
        machine_generated: true,
    },
];

/// Finds a locale descriptor by identifier.
#[must_use]
pub fn find_locale(id: &str) -> Option<&'static LocaleDescriptor> {
    LOCALE_DESCRIPTORS
        .iter()
        .find(|descriptor| descriptor.id == id)
}

/// Returns whether a locale identifier is a supported launch or pseudo locale.
#[must_use]
pub fn is_supported_locale(id: &str) -> bool {
    find_locale(id).is_some()
}

/// Locale operation errors.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocaleError {
    /// Locale identifier is not shipped.
    UnsupportedLocale(String),
    /// ICU4X collation data construction failed.
    CollationData(String),
}

impl fmt::Display for LocaleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedLocale(id) => write!(f, "unsupported UI locale {id}"),
            Self::CollationData(reason) => write!(f, "collation data unavailable: {reason}"),
        }
    }
}

impl core::error::Error for LocaleError {}

/// Canonicalizes display text to Unicode NFC with ICU4X.
#[must_use]
pub fn normalize_for_display(text: &str) -> String {
    let normalizer = ComposingNormalizer::new_nfc();
    normalizer.normalize(text).into_owned()
}

/// Compares two labels using ICU4X locale-aware collation.
///
/// # Errors
///
/// Returns [`LocaleError::UnsupportedLocale`] for unknown locales or
/// [`LocaleError::CollationData`] if ICU4X data cannot be constructed.
pub fn collate(locale_id: &str, left: &str, right: &str) -> Result<Ordering, LocaleError> {
    let descriptor = find_locale(locale_id)
        .ok_or_else(|| LocaleError::UnsupportedLocale(String::from(locale_id)))?;
    // The pseudo-locale uses English collation while its strings test layout.
    let lang = if descriptor.intl_locale.is_empty() {
        "en"
    } else {
        descriptor.intl_locale
    };
    let locale = Locale::from_str(lang)
        .map_err(|error| LocaleError::CollationData(format!("invalid locale {lang}: {error}")))?;
    let preferences: CollatorPreferences = locale.into();
    let collator = Collator::try_new(preferences, CollatorOptions::default())
        .map_err(|error| LocaleError::CollationData(error.to_string()))?;
    Ok(collator.compare(left, right))
}

/// Sorts labels in place using ICU4X locale-aware collation.
///
/// # Errors
///
/// Returns [`LocaleError`] from [`collate`].
pub fn sort_labels(locale_id: &str, labels: &mut [String]) -> Result<(), LocaleError> {
    let descriptor = find_locale(locale_id)
        .ok_or_else(|| LocaleError::UnsupportedLocale(String::from(locale_id)))?;
    let lang = if descriptor.intl_locale.is_empty() {
        "en"
    } else {
        descriptor.intl_locale
    };
    let locale = Locale::from_str(lang)
        .map_err(|error| LocaleError::CollationData(format!("invalid locale {lang}: {error}")))?;
    let preferences: CollatorPreferences = locale.into();
    let collator = Collator::try_new(preferences, CollatorOptions::default())
        .map_err(|error| LocaleError::CollationData(error.to_string()))?;
    labels.sort_by(|left, right| collator.compare(left, right));
    Ok(())
}
