use super::*;

#[test]
fn memory_stream_write_then_read() {
    unsafe {
        let ms = new_memory_stream();
        let data = b"Hello, VST3!";
        let mut written: int32 = 0;
        let result = ms_write(
            ms as *mut IBStream,
            data.as_ptr() as *mut c_void,
            data.len() as int32,
            &mut written,
        );
        assert_eq!(result, kResultOk);
        assert_eq!(written, data.len() as int32);
        assert_eq!((*ms).data, data);
        assert_eq!((*ms).pos, data.len());

        let mut new_pos: int64 = 0;
        let result = ms_seek(
            ms as *mut IBStream,
            0,
            kIBSeekSet as int32,
            &mut new_pos,
        );
        assert_eq!(result, kResultOk);
        assert_eq!(new_pos, 0);

        let mut buf = [0u8; 32];
        let mut bytes_read: int32 = 0;
        let result = ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as int32,
            &mut bytes_read,
        );
        assert_eq!(result, kResultOk);
        assert_eq!(bytes_read, data.len() as int32);
        assert_eq!(&buf[..data.len()], data);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_from_data() {
    unsafe {
        let data = vec![1, 2, 3, 4, 5];
        let ms = new_memory_stream_from_data(data.clone());
        assert_eq!((*ms).pos, 0);
        assert_eq!((*ms).data, data);

        let mut buf = [0u8; 8];
        let mut bytes_read: int32 = 0;
        let result = ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as int32,
            &mut bytes_read,
        );
        assert_eq!(result, kResultOk);
        assert_eq!(bytes_read, 5);
        assert_eq!(&buf[..5], &[1, 2, 3, 4, 5]);
        assert_eq!((*ms).pos, 5);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_read_past_end() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![10, 20]);
        (*ms).pos = 2;

        let mut buf = [0u8; 4];
        let mut bytes_read: int32 = 0;
        let result = ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            4,
            &mut bytes_read,
        );
        assert_eq!(result, kResultOk);
        assert_eq!(bytes_read, 0);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_partial_read() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![1, 2, 3, 4, 5]);
        let mut buf = [0u8; 3];
        let mut bytes_read: int32 = 0;
        ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            3,
            &mut bytes_read,
        );
        assert_eq!(bytes_read, 3);
        assert_eq!(&buf, &[1, 2, 3]);
        assert_eq!((*ms).pos, 3);

        ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            3,
            &mut bytes_read,
        );
        assert_eq!(bytes_read, 2);
        assert_eq!(&buf[..2], &[4, 5]);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_seek_set() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 100]);
        let mut result_pos: int64 = 0;

        let r = ms_seek(ms as *mut IBStream, 50, kIBSeekSet as int32, &mut result_pos);
        assert_eq!(r, kResultOk);
        assert_eq!(result_pos, 50);
        assert_eq!((*ms).pos, 50);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_seek_cur() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 100]);
        (*ms).pos = 30;
        let mut result_pos: int64 = 0;

        let r = ms_seek(ms as *mut IBStream, 20, kIBSeekCur as int32, &mut result_pos);
        assert_eq!(r, kResultOk);
        assert_eq!(result_pos, 50);
        assert_eq!((*ms).pos, 50);

        let r = ms_seek(ms as *mut IBStream, -10, kIBSeekCur as int32, &mut result_pos);
        assert_eq!(r, kResultOk);
        assert_eq!(result_pos, 40);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_seek_end() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 100]);
        let mut result_pos: int64 = 0;

        let r = ms_seek(ms as *mut IBStream, 0, kIBSeekEnd as int32, &mut result_pos);
        assert_eq!(r, kResultOk);
        assert_eq!(result_pos, 100);

        let r = ms_seek(ms as *mut IBStream, -10, kIBSeekEnd as int32, &mut result_pos);
        assert_eq!(r, kResultOk);
        assert_eq!(result_pos, 90);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_seek_negative_result_fails() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 10]);
        let mut result_pos: int64 = 0;

        let r = ms_seek(ms as *mut IBStream, -1, kIBSeekSet as int32, &mut result_pos);
        assert_eq!(r, kInvalidArgument);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_seek_invalid_mode() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 10]);
        let mut result_pos: int64 = 0;

        let r = ms_seek(ms as *mut IBStream, 0, 99, &mut result_pos);
        assert_eq!(r, kInvalidArgument);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_tell() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![0; 50]);
        (*ms).pos = 25;
        let mut pos: int64 = 0;

        let r = ms_tell(ms as *mut IBStream, &mut pos);
        assert_eq!(r, kResultOk);
        assert_eq!(pos, 25);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_write_extends_buffer() {
    unsafe {
        let ms = new_memory_stream();
        let data1 = b"ABC";
        let mut written: int32 = 0;
        ms_write(
            ms as *mut IBStream,
            data1.as_ptr() as *mut c_void,
            3,
            &mut written,
        );
        assert_eq!((*ms).data.len(), 3);
        assert_eq!((*ms).pos, 3);

        (*ms).pos = 10;
        let data2 = b"XY";
        ms_write(
            ms as *mut IBStream,
            data2.as_ptr() as *mut c_void,
            2,
            &mut written,
        );
        assert_eq!((*ms).data.len(), 12);
        assert_eq!((&(*ms).data)[10], b'X');
        assert_eq!((&(*ms).data)[11], b'Y');
        assert_eq!((&(*ms).data)[3], 0);
        assert_eq!((&(*ms).data)[9], 0);

        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_read_null_buffer() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![1, 2, 3]);
        let r = ms_read(ms as *mut IBStream, std::ptr::null_mut(), 3, std::ptr::null_mut());
        assert_eq!(r, kInvalidArgument);
        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_write_null_buffer() {
    unsafe {
        let ms = new_memory_stream();
        let r = ms_write(ms as *mut IBStream, std::ptr::null_mut(), 3, std::ptr::null_mut());
        assert_eq!(r, kInvalidArgument);
        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_read_negative_bytes() {
    unsafe {
        let ms = new_memory_stream_from_data(vec![1, 2, 3]);
        let mut buf = [0u8; 4];
        let r = ms_read(
            ms as *mut IBStream,
            buf.as_mut_ptr() as *mut c_void,
            -1,
            std::ptr::null_mut(),
        );
        assert_eq!(r, kInvalidArgument);
        release_memory_stream(ms);
    }
}

#[test]
fn memory_stream_ref_counting() {
    unsafe {
        let ms = new_memory_stream();
        let count = ms_add_ref(ms as *mut FUnknown);
        assert_eq!(count, 2);

        let count = ms_release(ms as *mut FUnknown);
        assert_eq!(count, 1);

        let count = ms_release(ms as *mut FUnknown);
        assert_eq!(count, 0);
    }
}
