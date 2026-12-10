use super::*;

pub(super) fn category_from_subcategories(sub: &str) -> PluginCategory {
    let parts: Vec<&str> = sub.split('|').map(|s| s.trim()).collect();

    for part in &parts {
        let p = part.to_lowercase();
        match p.as_str() {
            "reverb" => return PluginCategory::Reverb,
            "delay" => return PluginCategory::Delay,
            "distortion" => return PluginCategory::Distortion,
            "dynamics" => return PluginCategory::Dynamics,
            "eq" => return PluginCategory::Equaliser,
            "filter" => return PluginCategory::Filter,
            "chorus" | "flanger" | "phaser" | "modulation" => return PluginCategory::Chorus,
            "compressor" => return PluginCategory::Compressor,
            "limiter" => return PluginCategory::Limiter,
            "amplifier" | "amp" => return PluginCategory::Amplifier,
            "mixer" => return PluginCategory::Mixer,
            "instrument" | "synth" | "sampler" | "drum" => return PluginCategory::Instrument,
            "analyzer" => return PluginCategory::Analyser,
            "spatial" | "surround" => return PluginCategory::Spatial,
            "generator" => return PluginCategory::Generator,
            "utility" | "tools" => return PluginCategory::Utility,
            _ => {}
        }
    }

    if parts.contains(&"Fx") {
        return PluginCategory::Filter;
    }
    if parts.contains(&"Instrument") {
        return PluginCategory::Instrument;
    }

    PluginCategory::Other("VST3".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_reverb() {
        assert_eq!(category_from_subcategories("Fx|Reverb"), PluginCategory::Reverb);
    }

    #[test]
    fn category_delay() {
        assert_eq!(category_from_subcategories("Fx|Delay"), PluginCategory::Delay);
    }

    #[test]
    fn category_distortion() {
        assert_eq!(category_from_subcategories("Fx|Distortion"), PluginCategory::Distortion);
    }

    #[test]
    fn category_dynamics() {
        assert_eq!(category_from_subcategories("Fx|Dynamics"), PluginCategory::Dynamics);
    }

    #[test]
    fn category_eq() {
        assert_eq!(category_from_subcategories("Fx|EQ"), PluginCategory::Equaliser);
    }

    #[test]
    fn category_filter() {
        assert_eq!(category_from_subcategories("Fx|Filter"), PluginCategory::Filter);
    }

    #[test]
    fn category_chorus_variants() {
        assert_eq!(category_from_subcategories("Fx|Chorus"), PluginCategory::Chorus);
        assert_eq!(category_from_subcategories("Fx|Flanger"), PluginCategory::Chorus);
        assert_eq!(category_from_subcategories("Fx|Phaser"), PluginCategory::Chorus);
        assert_eq!(category_from_subcategories("Fx|Modulation"), PluginCategory::Chorus);
    }

    #[test]
    fn category_compressor() {
        assert_eq!(category_from_subcategories("Fx|Compressor"), PluginCategory::Compressor);
    }

    #[test]
    fn category_limiter() {
        assert_eq!(category_from_subcategories("Fx|Limiter"), PluginCategory::Limiter);
    }

    #[test]
    fn category_amplifier() {
        assert_eq!(category_from_subcategories("Fx|Amplifier"), PluginCategory::Amplifier);
        assert_eq!(category_from_subcategories("Fx|Amp"), PluginCategory::Amplifier);
    }

    #[test]
    fn category_mixer() {
        assert_eq!(category_from_subcategories("Fx|Mixer"), PluginCategory::Mixer);
    }

    #[test]
    fn category_instrument_variants() {
        assert_eq!(category_from_subcategories("Instrument|Synth"), PluginCategory::Instrument);
        assert_eq!(category_from_subcategories("Instrument|Sampler"), PluginCategory::Instrument);
        assert_eq!(category_from_subcategories("Instrument|Drum"), PluginCategory::Instrument);
        assert_eq!(category_from_subcategories("Instrument"), PluginCategory::Instrument);
    }

    #[test]
    fn category_analyzer() {
        assert_eq!(category_from_subcategories("Fx|Analyzer"), PluginCategory::Analyser);
    }

    #[test]
    fn category_spatial() {
        assert_eq!(category_from_subcategories("Fx|Spatial"), PluginCategory::Spatial);
        assert_eq!(category_from_subcategories("Fx|Surround"), PluginCategory::Spatial);
    }

    #[test]
    fn category_generator() {
        assert_eq!(category_from_subcategories("Generator"), PluginCategory::Generator);
    }

    #[test]
    fn category_utility() {
        assert_eq!(category_from_subcategories("Fx|Tools"), PluginCategory::Utility);
        assert_eq!(category_from_subcategories("Utility"), PluginCategory::Utility);
    }

    #[test]
    fn category_fx_fallback() {
        assert_eq!(category_from_subcategories("Fx"), PluginCategory::Filter);
    }

    #[test]
    fn category_unknown_fallback() {
        assert_eq!(
            category_from_subcategories("SomethingUnknown"),
            PluginCategory::Other("VST3".to_string()),
        );
    }

    #[test]
    fn category_empty_string() {
        assert_eq!(
            category_from_subcategories(""),
            PluginCategory::Other("VST3".to_string()),
        );
    }

    #[test]
    fn category_first_match_wins() {
        assert_eq!(category_from_subcategories("Reverb|Delay"), PluginCategory::Reverb);
        assert_eq!(category_from_subcategories("Delay|Reverb"), PluginCategory::Delay);
    }

    #[test]
    fn category_case_insensitive() {
        assert_eq!(category_from_subcategories("REVERB"), PluginCategory::Reverb);
        assert_eq!(category_from_subcategories("reverb"), PluginCategory::Reverb);
        assert_eq!(category_from_subcategories("Reverb"), PluginCategory::Reverb);
    }

    #[test]
    fn category_whitespace_trimming() {
        assert_eq!(category_from_subcategories("Fx | Reverb "), PluginCategory::Reverb);
        assert_eq!(category_from_subcategories(" Delay | Fx "), PluginCategory::Delay);
    }
}
