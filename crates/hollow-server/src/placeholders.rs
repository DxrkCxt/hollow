// SPDX-License-Identifier: GPL-3.0-only

//! `{player}`, `{online}`, `{ping}`, … expansion for messages, NPC names, menus.

#[derive(Clone, Debug, Default)]
pub struct Placeholders {
    pub player: String,
    pub uuid: String,
    pub online: i32,
    pub max: i32,
    pub ping: i32,
    pub version: String,
    pub address: String,
}

impl Placeholders {
    pub fn apply(&self, input: &str) -> String {
        if !input.contains('{') {
            return input.to_string();
        }
        let max = if self.max <= 0 {
            "∞".to_string()
        } else {
            self.max.to_string()
        };
        input
            .replace("{player}", &self.player)
            .replace("{username}", &self.player)
            .replace("{name}", &self.player)
            .replace("{nick}", &self.player)
            .replace("{uuid}", &self.uuid)
            .replace("{online}", &self.online.to_string())
            .replace("{max}", &max)
            .replace("{ping}", &self.ping.to_string())
            .replace("{version}", &self.version)
            .replace("{address}", &self.address)
    }
}

#[cfg(test)]
mod tests {
    use super::Placeholders;

    #[test]
    fn expands_common_tokens() {
        let p = Placeholders {
            player: "Steve".into(),
            uuid: "069a79f4-44e9-4726-a5be-fca90e38aaf5".into(),
            online: 3,
            max: 0,
            ping: 42,
            version: "1.21.4".into(),
            address: "127.0.0.1".into(),
        };
        assert_eq!(
            p.apply("<gray>{player} ({online}/{max}) ping {ping}ms"),
            "<gray>Steve (3/∞) ping 42ms"
        );
        assert_eq!(p.apply("hi {nick}"), "hi Steve");
        assert_eq!(p.apply("no tokens"), "no tokens");
    }
}
