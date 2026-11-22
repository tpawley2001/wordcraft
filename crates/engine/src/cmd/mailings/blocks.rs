//! The choices Insert Address Block and Insert Greeting Line offer, and the field codes they make.
//! Each list is one table of (what the dialog shows, the format text it stands for), so an entry
//! can be corrected in one place. The shown names follow Word's sample recipient, Joshua Randall Jr.

use serde_json::{Value, json};

use super::{address_block_code, greeting_line_code};

/// Insert recipient's name in this format: the shown sample and its name tokens.
pub const ADDRESS_NAME_FORMATS: [(&str, &str); 7] = [
    ("Joshua", "<<_FIRST0_>>"),
    ("Joshua Randall Jr.", "<<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Joshua Q. Randall Jr.", "<<_FIRST0_>><< _MIDDLE0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Josh Randall Jr.", "<<_TITLE0_ >><<_NICK0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Josh Q. Randall Jr.", "<<_TITLE0_ >><<_NICK0_>><< _MIDDLE0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Joshua Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Joshua Q. Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _MIDDLE0_>><< _LAST0_>><< _SUFFIX0_>>"),
];

/// The name format Insert Address Block starts with (Mr. Joshua Randall Jr.).
pub const ADDRESS_NAME_DEFAULT: usize = 5;

/// The company line, after the name; it drops out when the recipient has no company.
const COMPANY_LINE: &str = "<<\r_COMPANY_>>";
/// The postal address lines; each drops out when its parts are empty.
const POSTAL_LINES: &str = "<<\r_STREET1_>><<\r_STREET2_>><<\r_CITY_>><<, _STATE_>><< _POSTAL_>>";
/// The country/region line.
const COUNTRY_LINE: &str = "<<\r_COUNTRY_>>";

/// Insert Address Block's country/region choices, in the order of its options (the `country`
/// parameter of `mailings.addressBlock`).
pub const COUNTRY_CHOICES: [&str; 3] =
    ["Never include the country/region", "Always include the country/region", "Only include the country/region if different than:"];

/// Greeting line format: the salutations (shown, text).
pub const GREETING_SALUTATIONS: [(&str, &str); 3] = [("Dear", "Dear"), ("To", "To"), ("(none)", "")];

/// Greeting line format: the name formats (shown sample, name tokens). Only the name orders a
/// GREETINGLINE field accepts are offered: a field with another order always shows the greeting
/// for invalid recipient names.
pub const GREETING_NAMES: [(&str, &str); 7] = [
    ("Joshua", "<<_FIRST0_>>"),
    ("Josh", "<<_NICK0_>>"),
    ("Joshua Randall Jr.", "<<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Josh Randall Jr.", "<<_NICK0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Randall", "<<_TITLE0_ >><<_LAST0_>>"),
    ("Mr. Josh Randall Jr.", "<<_TITLE0_ >><<_NICK0_>><< _LAST0_>><< _SUFFIX0_>>"),
    ("Mr. Joshua Randall Jr.", "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>"),
];

/// The greeting name Insert Greeting Line starts with (Mr. Randall).
pub const GREETING_NAME_DEFAULT: usize = 4;

/// Greeting line format: the punctuation after the name (shown, text).
pub const GREETING_PUNCTUATION: [(&str, &str); 3] = [(",", ","), (":", ":"), ("(none)", "")];

/// Greeting line for invalid recipient names (shown, text).
pub const GREETING_INVALID: [(&str, &str); 3] =
    [("Dear Sir or Madam,", "Dear Sir or Madam,"), ("To Whom It May Concern:", "To Whom It May Concern:"), ("(none)", "")];

/// Insert Address Block's choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressBlockChoice {
    /// An index into [`ADDRESS_NAME_FORMATS`].
    pub name: usize,
    pub company: bool,
    pub postal: bool,
    /// An index into [`COUNTRY_CHOICES`]: 0 never, 1 always, 2 unless it is `exclude`.
    pub country: u8,
    pub exclude: String,
    /// Format the address according to the destination country/region.
    pub destination: bool,
}

impl Default for AddressBlockChoice {
    fn default() -> Self {
        AddressBlockChoice { name: ADDRESS_NAME_DEFAULT, company: true, postal: true, country: 2, exclude: "United States".into(), destination: true }
    }
}

impl AddressBlockChoice {
    /// The field's format: the name, then the company, then the postal address and country.
    pub fn format(&self) -> String {
        let mut f = ADDRESS_NAME_FORMATS.get(self.name).or(ADDRESS_NAME_FORMATS.get(ADDRESS_NAME_DEFAULT)).map_or("", |(_, t)| t).to_string();
        if self.company {
            f.push_str(COMPANY_LINE);
        }
        if self.postal {
            f.push_str(POSTAL_LINES);
            if self.country != 0 {
                f.push_str(COUNTRY_LINE);
            }
        }
        f
    }

    /// The `mailings.addressBlock` parameters for these choices.
    pub fn params(&self) -> Value {
        let mut v = json!({"format": self.format(), "destination": self.destination});
        if self.postal {
            let country = self.country.min(2);
            v["country"] = json!(country);
            if country == 2 {
                v["exclude"] = json!(self.exclude);
            }
        }
        v
    }

    /// The ADDRESSBLOCK field code OK inserts.
    pub fn code(&self) -> String {
        let country = self.postal.then_some(u64::from(self.country.min(2)));
        let exclude = (country == Some(2)).then_some(self.exclude.as_str());
        address_block_code(Some(&self.format()), country, exclude, self.destination)
    }
}

/// Insert Greeting Line's choices, each an index into its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GreetingLineChoice {
    pub salutation: usize,
    pub name: usize,
    pub punctuation: usize,
    pub invalid: usize,
}

impl Default for GreetingLineChoice {
    fn default() -> Self {
        GreetingLineChoice { salutation: 0, name: GREETING_NAME_DEFAULT, punctuation: 0, invalid: 0 }
    }
}

fn text(list: &[(&'static str, &'static str)], i: usize) -> &'static str {
    list.get(i).map_or("", |(_, t)| t)
}

impl GreetingLineChoice {
    /// The field's format: salutation, name and punctuation.
    pub fn format(&self) -> String {
        let mut f = String::new();
        let salutation = text(&GREETING_SALUTATIONS, self.salutation);
        if !salutation.is_empty() {
            f.push_str(&format!("<<_BEFORE_ {salutation} >>"));
        }
        f.push_str(text(&GREETING_NAMES, self.name));
        let punctuation = text(&GREETING_PUNCTUATION, self.punctuation);
        if !punctuation.is_empty() {
            f.push_str(&format!("<<_AFTER_ {punctuation}>>"));
        }
        f
    }

    /// The greeting for invalid recipient names ("" for none).
    pub fn alt(&self) -> &'static str {
        text(&GREETING_INVALID, self.invalid)
    }

    /// The `mailings.greetingLine` parameters for these choices.
    pub fn params(&self) -> Value {
        json!({"format": self.format(), "alt": self.alt()})
    }

    /// The GREETINGLINE field code OK inserts.
    pub fn code(&self) -> String {
        greeting_line_code(Some(&self.format()), Some(self.alt()))
    }
}
