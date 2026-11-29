// SPDX-License-Identifier: GPL-3.0-only

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardingType {
    None,
    Legacy,
    Modern,
    BungeeGuard,
}

#[derive(Clone, Debug)]
pub struct InfoForwarding {
    pub forwarding_type: ForwardingType,
    pub secret_key: Vec<u8>,
    pub tokens: Vec<String>,
}

impl Default for InfoForwarding {
    fn default() -> Self {
        InfoForwarding {
            forwarding_type: ForwardingType::None,
            secret_key: Vec::new(),
            tokens: Vec::new(),
        }
    }
}

impl InfoForwarding {
    pub fn has_token(&self, token: Option<&str>) -> bool {
        let Some(t) = token else {
            return false;
        };
        let t_bytes = t.as_bytes();
        let mut matched = 0u8;
        for candidate in &self.tokens {
            matched |= ct_eq(candidate.as_bytes(), t_bytes);
        }
        matched != 0
    }

    pub fn is_none(&self) -> bool {
        self.forwarding_type == ForwardingType::None
    }
    pub fn is_legacy(&self) -> bool {
        self.forwarding_type == ForwardingType::Legacy
    }
    pub fn is_modern(&self) -> bool {
        self.forwarding_type == ForwardingType::Modern
    }
    pub fn is_bungee_guard(&self) -> bool {
        self.forwarding_type == ForwardingType::BungeeGuard
    }
}

/// Constant-time byte slice equality returning `1` when equal, `0` otherwise.
fn ct_eq(a: &[u8], b: &[u8]) -> u8 {
    let mut diff = a.len() ^ b.len();
    let shared = a.len().min(b.len());
    for i in 0..shared {
        diff |= usize::from(a[i] ^ b[i]);
    }
    u8::from(diff == 0)
}
