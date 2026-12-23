use super::*;
use crate::tempo::{GraphTime, Meter, Tempo};

pub(super) const TEMPO_FILE: &str = "tempo.json";

impl AppController {
    pub(super) fn load_tempo(mut self: Pin<&mut Self>) {
        let tempo = load_config::<Tempo>(TEMPO_FILE)
            .ok()
            .flatten()
            .unwrap_or_default();
        self.as_mut().rust_mut().tap = crate::tempo::TapTempo::default();
        self.as_mut().apply_tempo(tempo, false);
    }

    pub(super) fn apply_tempo(mut self: Pin<&mut Self>, tempo: Tempo, save: bool) {
        let tempo = tempo.sanitized();
        let changed = self.rust().tempo != tempo;
        self.as_mut().rust_mut().tempo = tempo;
        self.as_mut().set_tempo_bpm(tempo.bpm);
        self.as_mut().set_tempo_beats_per_bar(tempo.beats_per_bar as i32);
        self.as_mut().set_tempo_beat_unit(tempo.beat_unit as i32);
        self.as_mut().set_tempo_follow_graph(tempo.follow_graph);
        if let Some(tx) = &self.rust().cmd_tx {
            let _ = tx.send(PwCommand::SetTempo(tempo));
        }
        if save && changed {
            let json = serde_json::to_string_pretty(&tempo).unwrap_or_default();
            write_config(TEMPO_FILE, json.as_bytes(), false);
        }
    }

    pub(super) fn show_graph_tempo(mut self: Pin<&mut Self>, time: GraphTime) {
        self.as_mut().set_graph_transport(match time.playing {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        });
        let (bpm, beats_per_bar, beat_unit) = match time.meter {
            Some(m) => (m.bpm, m.beats_per_bar as i32, m.beat_unit as i32),
            None => (0.0, 0, 0),
        };
        self.as_mut().set_graph_tempo_bpm(bpm);
        self.as_mut().set_graph_tempo_beats_per_bar(beats_per_bar);
        self.as_mut().set_graph_tempo_beat_unit(beat_unit);
    }

    pub(super) fn graph_meter(&self) -> Option<Meter> {
        let rust = self.rust();
        (rust.graph_tempo_bpm > 0.0 && rust.active_plugin_count > 0).then_some(Meter {
            bpm: rust.graph_tempo_bpm,
            beats_per_bar: rust.graph_tempo_beats_per_bar as u32,
            beat_unit: rust.graph_tempo_beat_unit as u32,
        })
    }

    pub(super) fn tempo_json(&self) -> serde_json::Value {
        let tempo = self.rust().tempo;
        let graph = self.graph_meter();
        let effective = match graph {
            Some(m) if tempo.follow_graph => m,
            _ => tempo.meter(),
        };
        serde_json::json!({
            "bpm": tempo.bpm,
            "beatsPerBar": tempo.beats_per_bar,
            "beatUnit": tempo.beat_unit,
            "followGraph": tempo.follow_graph,
            "graph": graph.map(|m| serde_json::json!({
                "bpm": m.bpm,
                "beatsPerBar": m.beats_per_bar,
                "beatUnit": m.beat_unit,
            })),
            "transport": match self.rust().graph_transport {
                1 => serde_json::json!("stopped"),
                2 => serde_json::json!("playing"),
                _ => serde_json::Value::Null,
            },
            "effective": {
                "bpm": effective.bpm,
                "beatsPerBar": effective.beats_per_bar,
                "beatUnit": effective.beat_unit,
            },
        })
    }

    pub(super) fn set_tempo_bpm_value(self: Pin<&mut Self>, bpm: f64) {
        let tempo = Tempo {
            bpm,
            ..self.rust().tempo
        };
        self.apply_tempo(tempo, true);
    }

    pub(super) fn tap_tempo_now(mut self: Pin<&mut Self>) -> Option<f64> {
        let bpm = self.as_mut().rust_mut().tap.tap(Instant::now())?;
        self.as_mut().set_tempo_bpm_value(bpm);
        Some(self.rust().tempo.bpm)
    }

    pub fn change_tempo(self: Pin<&mut Self>, bpm: f64, beats_per_bar: i32, beat_unit: i32) {
        let tempo = Tempo {
            bpm,
            beats_per_bar: beats_per_bar.max(0) as u32,
            beat_unit: beat_unit.max(0) as u32,
            ..self.rust().tempo
        };
        self.apply_tempo(tempo, true);
    }

    pub fn follow_graph_tempo(self: Pin<&mut Self>, on: bool) {
        let tempo = Tempo {
            follow_graph: on,
            ..self.rust().tempo
        };
        self.apply_tempo(tempo, true);
    }

    pub fn tap_tempo(self: Pin<&mut Self>) -> f64 {
        self.tap_tempo_now().unwrap_or(0.0)
    }
}
