// BuildBroker
// Copyright 2026 Julio Merino.
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
// * Redistributions of source code must retain the above copyright
//   notice, this list of conditions and the following disclaimer.
// * Redistributions in binary form must reproduce the above copyright
//   notice, this list of conditions and the following disclaimer in the
//   documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! Job capacity configuration.

use anyhow::{Context, Result, ensure};

/// Parses a strictly positive decimal capacity.
pub fn parse(value: &str) -> Result<usize> {
    ensure!(
        !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()),
        "jobs must be a positive integer"
    );
    let jobs = value.parse().context("jobs must be a positive integer")?;
    ensure!(jobs > 0, "jobs must be positive");
    Ok(jobs)
}

/// Unit tests for this module.
#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn test_parse_valid() {
        assert_eq!(1, parse("1").unwrap());
        assert_eq!(16, parse("016").unwrap());
    }

    #[test]
    fn test_parse_invalid() {
        for value in
            ["", "0", "-1", "+1", " 1", "1.0", "NaN", "999999999999999999999999999999999999"]
        {
            assert!(parse(value).is_err(), "{value}");
        }
    }
}
