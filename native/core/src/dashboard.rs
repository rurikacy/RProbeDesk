use jni::{
    objects::{JClass, JDoubleArray},
    sys::{jboolean, jdoubleArray},
    JNIEnv,
};

const WINDOW_MS: f64 = 120_000.;
const MAX_POINTS: usize = 256; // 241 points at 2 Hz, with room for gap markers.
const STRIDE: usize = 6;

fn delay(focused: bool, elapsed: i64) -> i64 {
    let interval = if focused { 500 } else { 2500 };
    (interval - elapsed.max(0)).max(1)
}

// One self-contained series. Header: minimum and maximum. Each row contains
// time, raw value, target x/y and animation origin x/y in unit coordinates.
// A non-finite value breaks the line. No native history outlives its owner.
fn append(data: &mut Vec<f64>, now: f64, value: f64) {
    let rows = data[2..].as_chunks::<STRIDE>().0;
    let start = rows.partition_point(|r| r[0] < now - WINDOW_MS);
    let start = if rows.last().is_some_and(|r| r[0] > now) {
        rows.len()
    } else {
        start.max(rows.len().saturating_sub(MAX_POINTS - 2))
    };
    data.drain(2..2 + start * STRIDE);
    let rows = data[2..].as_chunks::<STRIDE>().0;
    let previous = rows.last();
    let span = (now - rows.first().map_or(now, |r| r[0])).max(5000.);
    let gap = previous.is_some_and(|r| now - r[0] > 5000.);
    let origin = previous.filter(|r| !gap && r[1].is_finite()).copied();
    if gap {
        data.extend([now - 1., f64::NAN, 0., f64::NAN, 0., f64::NAN]);
    }
    data.extend([now, value, 1., f64::NAN, 0., 0.]);

    let (bounds, tail) = data.split_at_mut(2);
    let rows = tail.as_chunks_mut::<STRIDE>().0;
    let mut min = f64::NAN;
    let mut max = f64::NAN;
    for &v in rows.iter().map(|r| &r[1]).filter(|v| v.is_finite()) {
        min = min.min(v);
        max = max.max(v);
    }
    bounds.copy_from_slice(&[min, max]);
    for r in &mut *rows {
        r[4] = r[2];
        r[5] = r[3];
        r[2] = 1. - (now - r[0]) / span;
        r[3] = if !r[1].is_finite() {
            f64::NAN
        } else if max == min {
            0.5
        } else {
            (r[1] - min) / (max - min)
        };
    }
    let last = rows.last_mut().unwrap();
    last[4] = origin.map_or(last[2], |r| r[2]);
    last[5] = origin.map_or(last[3], |r| r[3]);
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeDashboard_delayMillis(
    _: JNIEnv,
    _: JClass,
    focused: jboolean,
    elapsed: i64,
) -> i64 {
    delay(focused != 0, elapsed)
}

#[no_mangle]
pub extern "system" fn Java_dev_rprobedesk_NativeDashboard_append(
    mut env: JNIEnv,
    _: JClass,
    previous: JDoubleArray,
    now: i64,
    value: f64,
) -> jdoubleArray {
    let result = (|| -> jni::errors::Result<_> {
        let len = env.get_array_length(&previous)? as usize;
        if !(2..=2 + STRIDE * MAX_POINTS).contains(&len) || !(len - 2).is_multiple_of(STRIDE) {
            env.throw_new(
                "java/lang/IllegalArgumentException",
                "Invalid dashboard history",
            )?;
            return Err(jni::errors::Error::JavaException);
        }
        let mut data = Vec::with_capacity(len + 2 * STRIDE);
        data.resize(len, 0.);
        env.get_double_array_region(&previous, 0, &mut data)?;
        append(&mut data, now as f64, value);
        let array = env.new_double_array(data.len() as i32)?;
        env.set_double_array_region(&array, 0, &data)?;
        Ok(array.into_raw())
    })();
    result.unwrap_or_else(|error| {
        if matches!(env.exception_check(), Ok(false)) {
            let _ = env.throw_new("java/lang/IllegalStateException", error.to_string());
        }
        std::ptr::null_mut()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_include_time_spent_sampling() {
        assert_eq!(delay(true, 0), 500);
        assert_eq!(delay(true, 100), 400);
        assert_eq!(delay(false, 0), 2500);
        assert_eq!(delay(false, 80), 2420);
        assert_eq!(delay(true, 900), 1);
    }

    #[test]
    fn extrema_follow_the_two_minute_window_and_preserve_animation_origins() {
        let mut data = vec![0.; 2];
        for i in 0..=240 {
            append(&mut data, i as f64 * 500., i as f64 + 10.);
        }
        assert_eq!(&data[..2], &[10., 250.]);
        assert_eq!(data.len(), 2 + 241 * STRIDE);
        append(&mut data, 120_500., 10.);
        let rows = data[2..].as_chunks::<STRIDE>().0;
        assert_eq!(rows[0][..4], [500., 11., 0., 1. / 240.]);
        assert_eq!(rows.last().unwrap()[..4], [120_500., 10., 1., 0.]);
        assert_eq!(rows.last().unwrap()[4..], [1., 1.]);
        append(&mut data, 1., 42.);
        assert_eq!(&data[..2], &[42., 42.]);
        assert_eq!(data.len(), 2 + STRIDE);
    }

    #[test]
    fn zero_is_valid_flat_data_and_missing_samples_split_the_path() {
        let mut data = vec![0.; 2];
        append(&mut data, 0., f64::NAN);
        assert!(data[0].is_nan() && data[1].is_nan());
        append(&mut data, 500., 0.);
        append(&mut data, 1000., f64::INFINITY);
        append(&mut data, 1500., 0.);
        append(&mut data, 7000., 0.);
        assert_eq!(&data[..2], &[0., 0.]);
        let rows = data[2..].as_chunks::<STRIDE>().0;
        assert_eq!(rows.len(), 6);
        for pair in rows.chunks(2) {
            assert!(pair[0][3].is_nan());
            assert_eq!(pair[1][3], 0.5);
            assert_eq!(pair[1][5], 0.5);
        }
    }
}
