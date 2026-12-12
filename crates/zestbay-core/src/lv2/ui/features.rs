use super::*;

pub(super) struct UiHostFeatures {
    _urid_mapper: Arc<UridMapper>,
    urid_map: lv2_raw::urid::LV2UridMap,
    data_access: Option<LV2ExtensionDataFeature>,
    sample_rate: f32,
    options: [Lv2Option; 2],
    external_host: ExternalUiHost,
    human_id: CString,
    port_map: Lv2UiPortMap,
    resize: Option<zestbay_ui_toolkit::Lv2UiResize>,
    features: Vec<lv2_raw::core::LV2Feature>,
    feature_ptrs: Vec<*const lv2_raw::core::LV2Feature>,
}

impl UiHostFeatures {
    pub(super) fn new(
        urid_mapper: &Arc<UridMapper>,
        extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
        lv2_handle: *mut c_void,
        sample_rate: f32,
    ) -> Box<Self> {
        let sample_rate_urid = urid_mapper.map("http://lv2plug.in/ns/ext/parameters#sampleRate");
        let atom_float_urid = urid_mapper.map("http://lv2plug.in/ns/ext/atom#Float");

        let mut b = Box::new(UiHostFeatures {
            _urid_mapper: urid_mapper.clone(),
            urid_map: urid_mapper.as_lv2_urid_map(),
            data_access: extension_data_fn.map(|f| LV2ExtensionDataFeature { data_access: f }),
            sample_rate,
            options: [
                Lv2Option {
                    context: 0,
                    subject: 0,
                    key: sample_rate_urid,
                    size: std::mem::size_of::<f32>() as u32,
                    type_: atom_float_urid,
                    value: ptr::null(),
                },
                Lv2Option {
                    context: 0,
                    subject: 0,
                    key: 0,
                    size: 0,
                    type_: 0,
                    value: ptr::null(),
                },
            ],
            external_host: ExternalUiHost {
                ui_closed: None,
                plugin_human_id: ptr::null(),
            },
            human_id: CString::default(),
            port_map: Lv2UiPortMap {
                handle: ptr::null_mut(),
                port_index: None,
            },
            resize: None,
            features: Vec::new(),
            feature_ptrs: Vec::new(),
        });

        b.options[0].value = &b.sample_rate as *const f32 as *const c_void;

        b.features = b.base_features(lv2_handle);
        b.rebuild_ptrs();
        b
    }

    fn base_features(&mut self, lv2_handle: *mut c_void) -> Vec<lv2_raw::core::LV2Feature> {
        let mut features = Vec::with_capacity(5);
        features.push(lv2_raw::core::LV2Feature {
            uri: LV2_URID_MAP_URI.as_ptr(),
            data: &mut self.urid_map as *mut _ as *mut c_void,
        });
        if let Some(ref mut da) = self.data_access {
            features.push(lv2_raw::core::LV2Feature {
                uri: LV2_DATA_ACCESS_URI.as_ptr(),
                data: da as *mut _ as *mut c_void,
            });
        }
        if !lv2_handle.is_null() {
            features.push(lv2_raw::core::LV2Feature {
                uri: LV2_INSTANCE_ACCESS_URI.as_ptr(),
                data: lv2_handle,
            });
        }
        features.push(lv2_raw::core::LV2Feature {
            uri: LV2_OPTIONS_URI.as_ptr(),
            data: self.options.as_ptr() as *mut c_void,
        });
        features.push(lv2_raw::core::LV2Feature {
            uri: LV2_UI_IDLE_FEATURE_URI.as_ptr(),
            data: ptr::null_mut(),
        });
        features
    }

    pub(super) fn enable_port_map(&mut self, controller: *mut c_void) {
        self.port_map = Lv2UiPortMap {
            handle: controller,
            port_index: Some(port_index_callback),
        };
        self.features.push(lv2_raw::core::LV2Feature {
            uri: LV2_UI_PORT_MAP_URI.as_ptr(),
            data: &mut self.port_map as *mut Lv2UiPortMap as *mut c_void,
        });
        self.rebuild_ptrs();
    }

    pub(super) fn enable_embedding(&mut self, parent: *mut c_void, resize: zestbay_ui_toolkit::Lv2UiResize) {
        let resize = self.resize.insert(resize) as *mut zestbay_ui_toolkit::Lv2UiResize as *mut c_void;
        self.features.push(lv2_raw::core::LV2Feature {
            uri: LV2_UI_PARENT_URI.as_ptr(),
            data: parent,
        });
        self.features.push(lv2_raw::core::LV2Feature {
            uri: LV2_UI_RESIZE_URI.as_ptr(),
            data: resize,
        });
        self.rebuild_ptrs();
    }

    fn rebuild_ptrs(&mut self) {
        self.feature_ptrs = self
            .features
            .iter()
            .map(|f| f as *const _)
            .chain(std::iter::once(ptr::null()))
            .collect();
    }

    pub(super) fn enable_external_ui(&mut self, human_id: &str) {
        self.human_id = CString::new(human_id).unwrap_or_default();
        self.external_host = ExternalUiHost {
            ui_closed: Some(external_ui_closed),
            plugin_human_id: self.human_id.as_ptr(),
        };
        let host = &mut self.external_host as *mut ExternalUiHost as *mut c_void;
        self.features.push(lv2_raw::core::LV2Feature {
            uri: LV2_EXTERNAL_UI_HOST_URI.as_ptr(),
            data: host,
        });
        self.features.push(lv2_raw::core::LV2Feature {
            uri: LV2_EXTERNAL_UI_DEPRECATED_URI.as_ptr(),
            data: host,
        });
        self.rebuild_ptrs();
    }

    pub(super) fn as_ptr(&self) -> *const *const lv2_raw::core::LV2Feature {
        self.feature_ptrs.as_ptr()
    }
}
