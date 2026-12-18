use bl_runtime::ra::{RaAchievement, BAHAMUT_LAGOON_RA_GAME_ID};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

const RA_API_URL: &str = "https://retroachievements.org/dorequest.php";

#[derive(Debug)]
pub enum RaCommand {
    Login {
        username: String,
        secret: String, // accepts either RA password OR RA Connect Token
    },
    ConnectToken {
        username: String,
        token: String,
    },
    Award {
        username: String,
        token: String,
        achievement_id: u32,
        hardcore: bool,
    },
}

#[derive(Debug)]
pub enum RaEvent {
    Connected {
        username: String,
        token: String,
        achievements: Vec<RaAchievement>,
    },
    Awarded {
        achievement_id: u32,
        ok: bool,
    },
    Error(String),
}

pub struct RaClient {
    tx: Sender<RaCommand>,
    rx: Receiver<RaEvent>,
    pub connected: bool,
    pub status_text: String,
    pub achievements: Vec<RaAchievement>,
    pub prev_wram: Box<[u8; 0x20000]>,
    pub prev_sram: Vec<u8>,
}

impl RaClient {
    pub fn new() -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<RaCommand>();
        let (ev_tx, ev_rx) = mpsc::channel::<RaEvent>();

        thread::spawn(move || {
            while let Ok(cmd) = cmd_rx.recv() {
                match cmd {
                    RaCommand::Login { username, secret } => {
                        // 1. Try standard login2 (username + password)
                        match do_login(&username, &secret) {
                            Ok(token) => match fetch_patch_and_start(&username, &token) {
                                Ok(achievements) => {
                                    let _ = ev_tx.send(RaEvent::Connected {
                                        username,
                                        token,
                                        achievements,
                                    });
                                }
                                Err(e) => {
                                    let _ = ev_tx.send(RaEvent::Error(e));
                                }
                            },
                            Err(login_err) => {
                                // 2. Fallback: user may have pasted their RA Connect Token directly
                                match fetch_patch_and_start(&username, &secret) {
                                    Ok(achievements) => {
                                        let _ = ev_tx.send(RaEvent::Connected {
                                            username,
                                            token: secret,
                                            achievements,
                                        });
                                    }
                                    Err(_) => {
                                        let _ = ev_tx.send(RaEvent::Error(login_err));
                                    }
                                }
                            }
                        }
                    }
                    RaCommand::ConnectToken { username, token } => {
                        match fetch_patch_and_start(&username, &token) {
                            Ok(achievements) => {
                                let _ = ev_tx.send(RaEvent::Connected {
                                    username,
                                    token,
                                    achievements,
                                });
                            }
                            Err(e) => {
                                let _ = ev_tx.send(RaEvent::Error(e));
                            }
                        }
                    }
                    RaCommand::Award {
                        username,
                        token,
                        achievement_id,
                        hardcore,
                    } => {
                        let ok = do_award(&username, &token, achievement_id, hardcore).is_ok();
                        let _ = ev_tx.send(RaEvent::Awarded { achievement_id, ok });
                    }
                }
            }
        });

        Self {
            tx: cmd_tx,
            rx: ev_rx,
            connected: false,
            status_text: String::new(),
            achievements: Vec::new(),
            prev_wram: Box::new([0u8; 0x20000]),
            prev_sram: vec![0u8; 0x2000],
        }
    }

    pub fn login(&mut self, username: String, secret: String) {
        self.status_text = "Connecting to RetroAchievements...".into();
        let _ = self.tx.send(RaCommand::Login { username, secret });
    }

    pub fn connect_token(&mut self, username: String, token: String) {
        if username.is_empty() || token.is_empty() {
            return;
        }
        self.status_text = "Syncing RA #2257...".into();
        let _ = self.tx.send(RaCommand::ConnectToken { username, token });
    }

    pub fn award(&self, username: &str, token: &str, achievement_id: u32, hardcore: bool) {
        if username.is_empty() || token.is_empty() {
            return;
        }
        let _ = self.tx.send(RaCommand::Award {
            username: username.to_string(),
            token: token.to_string(),
            achievement_id,
            hardcore,
        });
    }

    pub fn poll_events(&mut self) -> Vec<RaEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            out.push(ev);
        }
        out
    }

    pub fn unlocked_count(&self) -> usize {
        self.achievements.iter().filter(|a| a.unlocked).count()
    }
}

fn parse_ureq_json(res: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    match res {
        Ok(resp) => resp.into_json::<Value>().map_err(|e| format!("Invalid JSON: {e}")),
        Err(ureq::Error::Status(code, resp)) => {
            if let Ok(v) = resp.into_json::<Value>() {
                if let Some(msg) = v.get("Error").and_then(|e| e.as_str()) {
                    return Err(format!("RA ({code}): {msg}"));
                }
            }
            Err(format!("RA HTTP {code}: check username/password"))
        }
        Err(ureq::Error::Transport(t)) => Err(format!("Network error: {}", t.kind())),
    }
}

fn do_login(username: &str, password: &str) -> Result<String, String> {
    let res = ureq::post(RA_API_URL)
        .set("User-Agent", "BahamutLagoonRWE/0.1 (Windows x64)")
        .send_form(&[("r", "login2"), ("u", username), ("p", password)]);
    let val = parse_ureq_json(res)?;
    if val.get("Success").and_then(|v| v.as_bool()) == Some(true) {
        val.get("Token")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| "Missing Token in RA response".to_string())
    } else {
        let msg = val
            .get("Error")
            .and_then(|v| v.as_str())
            .unwrap_or("Invalid credentials");
        Err(format!("RA: {msg}"))
    }
}

fn fetch_patch_and_start(username: &str, token: &str) -> Result<Vec<RaAchievement>, String> {
    let gid = BAHAMUT_LAGOON_RA_GAME_ID.to_string();
    let res = ureq::get(RA_API_URL)
        .set("User-Agent", "BahamutLagoonRWE/0.1 (Windows x64)")
        .query("r", "patch")
        .query("u", username)
        .query("t", token)
        .query("g", &gid)
        .call();
    let val = parse_ureq_json(res)?;
    if val.get("Success").and_then(|v| v.as_bool()) != Some(true) {
        let msg = val
            .get("Error")
            .and_then(|v| v.as_str())
            .unwrap_or("Failed to fetch RA #2257");
        return Err(format!("RA: {msg}"));
    }

    let _ = ureq::get(RA_API_URL)
        .set("User-Agent", "BahamutLagoonRWE/0.1 (Windows x64)")
        .query("r", "startsession")
        .query("u", username)
        .query("t", token)
        .query("g", &gid)
        .call();

    let mut list = Vec::new();
    if let Some(arr) = val
        .get("PatchData")
        .and_then(|p| p.get("Achievements"))
        .and_then(|a| a.as_array())
    {
        for item in arr {
            let id = item.get("ID").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let title = item
                .get("Title")
                .and_then(|v| v.as_str())
                .unwrap_or("Achievement")
                .to_string();
            let desc = item
                .get("Description")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let points = item.get("Points").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let badge = item
                .get("BadgeName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mem = item
                .get("MemAddr")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if id != 0 {
                list.push(RaAchievement::from_patch_entry(
                    id, title, desc, points, badge, mem, false,
                ));
            }
        }
    }
    Ok(list)
}

fn do_award(username: &str, token: &str, ach_id: u32, hardcore: bool) -> Result<(), String> {
    let a = ach_id.to_string();
    let h = if hardcore { "1" } else { "0" };
    let res = ureq::get(RA_API_URL)
        .set("User-Agent", "BahamutLagoonRWE/0.1 (Windows x64)")
        .query("r", "awardachievement")
        .query("u", username)
        .query("t", token)
        .query("a", &a)
        .query("h", h)
        .call();
    let val = parse_ureq_json(res)?;
    if val.get("Success").and_then(|v| v.as_bool()) == Some(true) {
        Ok(())
    } else {
        Err("RA award rejected".into())
    }
}
