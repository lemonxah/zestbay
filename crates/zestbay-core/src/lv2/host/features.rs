use super::*;

const LV2_RESIZE_PORT_URI: &std::ffi::CStr = c"http://lv2plug.in/ns/ext/resize-port#resize";
const LV2_URI_MAP_URI: &std::ffi::CStr = c"http://lv2plug.in/ns/ext/uri-map";

const LV2_HARD_RT_CAPABLE_URI: &std::ffi::CStr = c"http://lv2plug.in/ns/lv2core#hardRTCapable";
const LV2_IS_LIVE_URI: &std::ffi::CStr = c"http://lv2plug.in/ns/lv2core#isLive";
const LV2_IN_PLACE_BROKEN_URI: &std::ffi::CStr = c"http://lv2plug.in/ns/lv2core#inPlaceBroken";

#[repr(C)]
#[allow(non_camel_case_types)]
struct LV2_Resize_Port_Resize {
    data: *mut c_void,
    resize: unsafe extern "C" fn(data: *mut c_void, index: u32, size: usize) -> i32,
}

const LV2_RESIZE_PORT_ERR_NO_SPACE: i32 = 2;

unsafe extern "C" fn resize_port_stub(
    _data: *mut c_void,
    _index: u32,
    _size: usize,
) -> i32 {
    LV2_RESIZE_PORT_ERR_NO_SPACE
}

#[repr(C)]
#[allow(non_camel_case_types)]
struct LV2_URI_Map_Feature {
    callback_data: *mut c_void,
    uri_to_id: unsafe extern "C" fn(
        callback_data: *mut c_void,
        map: *const c_char,
        uri: *const c_char,
    ) -> u32,
}

unsafe extern "C" fn uri_map_callback(
    callback_data: *mut c_void,
    _map: *const c_char,
    uri: *const c_char,
) -> u32 {
    if callback_data.is_null() || uri.is_null() {
        return 0;
    }
    unsafe {
        let mapper = &*(callback_data as *const UridMapper);
        let uri_str = std::ffi::CStr::from_ptr(uri);
        mapper.map(uri_str.to_str().unwrap_or(""))
    }
}

pub(super) struct HostFeatureData {
    resize_port: LV2_Resize_Port_Resize,
    uri_map: LV2_URI_Map_Feature,
}

impl HostFeatureData {
    fn new(urid_mapper: &Arc<UridMapper>) -> Self {
        HostFeatureData {
            resize_port: LV2_Resize_Port_Resize {
                data: std::ptr::null_mut(),
                resize: resize_port_stub,
            },
            uri_map: LV2_URI_Map_Feature {
                callback_data: Arc::as_ptr(urid_mapper) as *mut c_void,
                uri_to_id: uri_map_callback,
            },
        }
    }

    fn features(&mut self) -> [lv2_raw::core::LV2Feature; 5] {
        let resize_port_feature = lv2_raw::core::LV2Feature {
            uri: LV2_RESIZE_PORT_URI.as_ptr(),
            data: &mut self.resize_port as *mut _ as *mut c_void,
        };
        let uri_map_feature = lv2_raw::core::LV2Feature {
            uri: LV2_URI_MAP_URI.as_ptr(),
            data: &mut self.uri_map as *mut _ as *mut c_void,
        };
        let hard_rt_feature = lv2_raw::core::LV2Feature {
            uri: LV2_HARD_RT_CAPABLE_URI.as_ptr(),
            data: std::ptr::null_mut(),
        };
        let is_live_feature = lv2_raw::core::LV2Feature {
            uri: LV2_IS_LIVE_URI.as_ptr(),
            data: std::ptr::null_mut(),
        };
        let in_place_broken_feature = lv2_raw::core::LV2Feature {
            uri: LV2_IN_PLACE_BROKEN_URI.as_ptr(),
            data: std::ptr::null_mut(),
        };
        [
            resize_port_feature,
            uri_map_feature,
            hard_rt_feature,
            is_live_feature,
            in_place_broken_feature,
        ]
    }
}

pub(super) struct HostSupport {
    pub(super) host_features: Box<HostFeatureData>,
    pub(super) state_path_setup: Lv2StatePathSetup,
    pub(super) worker_setup: Option<Lv2WorkerSetup>,
    pub(super) options_setup: Lv2OptionsSetup,
    pub(super) log_setup: Lv2LogSetup,
    pub(super) urid_unmap: Box<crate::lv2::urid::LV2UridUnmap>,
    pub(super) urid_map: Box<lv2_raw::urid::LV2UridMap>,
}

pub(super) struct FeatureSet {
    urid: lv2_raw::core::LV2Feature,
    urid_unmap: lv2_raw::core::LV2Feature,
    log: lv2_raw::core::LV2Feature,
    options: lv2_raw::core::LV2Feature,
    resize_port: lv2_raw::core::LV2Feature,
    uri_map: lv2_raw::core::LV2Feature,
    hard_rt: lv2_raw::core::LV2Feature,
    is_live: lv2_raw::core::LV2Feature,
    in_place_broken: lv2_raw::core::LV2Feature,
    path: [lv2_raw::core::LV2Feature; 3],
    buf_size: Vec<lv2_raw::core::LV2Feature>,
    worker: Option<lv2_raw::core::LV2Feature>,
}

impl HostSupport {
    pub(super) fn new(
        plugin_info: &Lv2PluginInfo,
        id: PluginInstanceId,
        sample_rate: f64,
        block_length: u32,
        urid_mapper: &Arc<UridMapper>,
    ) -> (Self, FeatureSet) {
        let mut urid_map = Box::new(urid_mapper.as_lv2_urid_map());
        let urid_feature = unsafe { UridMapper::make_feature(&mut *urid_map as *mut _) };
        let mut urid_unmap = Box::new(urid_mapper.as_lv2_urid_unmap());
        let urid_unmap_feature =
            unsafe { UridMapper::make_unmap_feature(&mut *urid_unmap as *mut _) };

        let log_setup = Lv2LogSetup::new(urid_mapper);
        let log_feature = log_setup.make_feature();

        let options_setup = Lv2OptionsSetup::new(urid_mapper, sample_rate, block_length);
        let options_feature = options_setup.make_feature();
        let buf_size_features = options_setup.make_buf_size_features();

        let worker_setup = Some(Lv2WorkerSetup::new());

        let state_path_setup = Lv2StatePathSetup::new(&plugin_info.uri, &format!("instance-{}", id));
        let path_features = state_path_setup.make_features();

        let mut host_features = Box::new(HostFeatureData::new(urid_mapper));
        let [
            resize_port_feature,
            uri_map_feature,
            hard_rt_feature,
            is_live_feature,
            in_place_broken_feature,
        ] = host_features.features();
        let worker_feature = worker_setup.as_ref().map(|ws| ws.make_feature());

        let feature_set = FeatureSet {
            urid: urid_feature,
            urid_unmap: urid_unmap_feature,
            log: log_feature,
            options: options_feature,
            resize_port: resize_port_feature,
            uri_map: uri_map_feature,
            hard_rt: hard_rt_feature,
            is_live: is_live_feature,
            in_place_broken: in_place_broken_feature,
            path: path_features,
            buf_size: buf_size_features,
            worker: worker_feature,
        };
        let support = HostSupport {
            host_features,
            state_path_setup,
            worker_setup,
            options_setup,
            log_setup,
            urid_unmap,
            urid_map,
        };
        (support, feature_set)
    }
}

impl FeatureSet {
    pub(super) fn list(&self) -> Vec<&lv2_raw::core::LV2Feature> {
        let mut features_v3: Vec<&lv2_raw::core::LV2Feature> = vec![
            &self.urid,
            &self.urid_unmap,
            &self.log,
            &self.options,
            &self.resize_port,
            &self.uri_map,
            &self.hard_rt,
            &self.is_live,
            &self.in_place_broken,
        ];
        for f in &self.path {
            features_v3.push(f);
        }
        for f in &self.buf_size {
            features_v3.push(f);
        }
        if let Some(ref worker_feature) = self.worker {
            features_v3.push(worker_feature);
        }
        features_v3
    }
}
