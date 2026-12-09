//! Port of `com.cburch.logisim.LogisimVersion` (parsing and ordering only).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogisimVersion {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
    pub suffix: String,
}

impl LogisimVersion {
    pub fn new(major: i32, minor: i32, patch: i32) -> Self {
        LogisimVersion {
            major,
            minor,
            patch,
            suffix: String::new(),
        }
    }

    /// `BuildInfo.version` (used by the loader when `source` is empty).
    pub fn current() -> Self {
        LogisimVersion {
            major: 5,
            minor: 1,
            patch: 0,
            suffix: "dev".into(),
        }
    }

    /// `LogisimVersion.fromString`: pattern `^(\d+.\d+.\d+)(.*)$`; anything else yields 0.0.0.
    pub fn from_string(s: &str) -> Self {
        let mut v = LogisimVersion::new(0, 0, 0);
        let b: Vec<char> = s.chars().collect();
        // `\d+` `.` `\d+` `.` `\d+` where each `.` is any character (backtracking is not
        // needed: digits are greedy and the separators are single characters).
        let mut i = 0;
        let mut parts = [0i32; 3];
        for (k, part) in parts.iter_mut().enumerate() {
            let st = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == st {
                return v;
            }
            let digits: String = b[st..i].iter().collect();
            match digits.parse::<i32>() {
                Ok(n) => *part = n,
                // Java: NumberFormatException -> IllegalArgumentException; treat as no match.
                Err(_) => return v,
            }
            if k < 2 {
                if i >= b.len() {
                    return v;
                }
                i += 1; // the `.` wildcard
            }
        }
        v.major = parts[0];
        v.minor = parts[1];
        v.patch = parts[2];
        let rest: String = b[i..].iter().collect();
        // A leading `-` separator is not part of the suffix text.
        v.suffix = rest.strip_prefix('-').unwrap_or(&rest).to_string();
        v
    }

    /// `compareTo`
    pub fn compare_to(&self, other: &LogisimVersion) -> i32 {
        let mut result = self.major.wrapping_sub(other.major);
        if result == 0 {
            result = self.minor.wrapping_sub(other.minor);
            if result == 0 {
                result = self.patch.wrapping_sub(other.patch);
            }
        }
        // QUIRK (kept): "no suffix" counts as newer than any suffix when all numbers are equal.
        if result == 0 {
            if self.suffix.is_empty() && !other.suffix.is_empty() {
                result = 1;
            } else if !self.suffix.is_empty() && other.suffix.is_empty() {
                result = -1;
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_compare() {
        let v = LogisimVersion::from_string("3.6.1");
        assert_eq!(v.compare_to(&LogisimVersion::new(3, 6, 1)), 0);
        let d = LogisimVersion::from_string("3.6.1dev");
        assert_eq!(d.compare_to(&LogisimVersion::new(3, 6, 1)), -1);
        assert!(LogisimVersion::from_string("4.1.0").compare_to(&LogisimVersion::new(3, 6, 1)) > 0);
        assert_eq!(
            LogisimVersion::from_string("junk"),
            LogisimVersion::new(0, 0, 0)
        );
    }
}
