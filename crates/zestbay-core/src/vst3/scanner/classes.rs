use super::*;

use super::category::category_from_subcategories;
use super::class_id::tuid_to_hex;

pub(super) unsafe fn collect_audio_classes(
    factory: &vst3::ComPtr<IPluginFactory>,
    bundle_str: &str,
    plugins: &mut Vec<PluginInfo>,
) {
    unsafe {
        let factory2: Option<vst3::ComPtr<IPluginFactory2>> = factory.cast();

        let count = factory.countClasses();

        for i in 0..count {
            let mut info: PClassInfo = std::mem::zeroed();
            if factory.getClassInfo(i, &mut info) != kResultOk {
                continue;
            }

            let category_str = read_cstr(&info.category);
            if category_str != "Audio Module Class" {
                continue;
            }

            let name = read_cstr(&info.name);
            let uri = tuid_to_hex(&info.cid);

            let (vendor, sub_categories) = vendor_and_sub_categories(factory2.as_ref(), i);

            plugins.push(audio_class_info(uri, name, vendor, &sub_categories, bundle_str));
        }

        drop(factory2);
    }
}

unsafe fn vendor_and_sub_categories(
    factory2: Option<&vst3::ComPtr<IPluginFactory2>>,
    i: int32,
) -> (Option<String>, String) {
    unsafe {
        let mut vendor: Option<String> = None;
        let mut sub_categories = String::new();

        if let Some(f2) = factory2 {
            let mut info2: PClassInfo2 = std::mem::zeroed();
            if f2.getClassInfo2(i, &mut info2) == kResultOk {
                let v = read_cstr(&info2.vendor);
                if !v.is_empty() {
                    vendor = Some(v);
                }
                sub_categories = read_cstr(&info2.subCategories);
            }
        }

        (vendor, sub_categories)
    }
}

fn audio_class_info(
    uri: String,
    name: String,
    vendor: Option<String>,
    sub_categories: &str,
    bundle_str: &str,
) -> PluginInfo {
    let plugin_category = category_from_subcategories(sub_categories);

    let is_instrument = sub_categories.contains("Instrument")
        || plugin_category == PluginCategory::Instrument;
    let (audio_inputs, audio_outputs) = if is_instrument {
        (0, 2)
    } else {
        (2, 2)
    };

    PluginInfo {
        uri,
        name,
        format: PluginFormat::Vst3,
        category: plugin_category,
        author: vendor,
        ports: Vec::new(),
        audio_inputs,
        audio_outputs,
        control_inputs: 0,
        control_outputs: 0,
        required_features: Vec::new(),
        compatible: true,
        has_ui: true,
        library_path: bundle_str.to_string(),
        ladspa_ids: Vec::new(),
    }
}

fn read_cstr(buf: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8(bytes).unwrap_or_else(|_| "?".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_cstr_basic() {
        let buf: Vec<std::ffi::c_char> = b"Hello\0World"
            .iter()
            .map(|&b| b as std::ffi::c_char)
            .collect();
        assert_eq!(read_cstr(&buf), "Hello");
    }

    #[test]
    fn read_cstr_empty() {
        let buf: Vec<std::ffi::c_char> = vec![0];
        assert_eq!(read_cstr(&buf), "");
    }

    #[test]
    fn read_cstr_no_null_terminator() {
        let buf: Vec<std::ffi::c_char> = b"NoNull"
            .iter()
            .map(|&b| b as std::ffi::c_char)
            .collect();
        assert_eq!(read_cstr(&buf), "NoNull");
    }
}
