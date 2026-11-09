/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use har_platform_api::camera::CameraCharacteristics;
use har_platform_api::camera::CameraColorFormat;
use har_platform_api::camera::CameraExteriorSceneArea;
use har_platform_api::camera::CameraIntrinsicParameters;
use har_platform_api::camera::CameraLensDistortionModel;
use har_platform_api::camera::CameraLensFacing;
use har_platform_api::camera::CameraLocation;
use har_platform_api::camera::CameraParameter;
use har_platform_api::camera::CameraParameterRange;
use har_platform_api::camera::CameraStreamConfiguration;
use har_platform_api::camera::FisheyeLensDistortionModel;
use har_platform_api::camera::FrameRate;
use har_platform_api::camera::Orientation;
use har_platform_api::camera::PolynomialLensDistortionModel;
use har_platform_api::camera::Rect;
use har_platform_api::camera::SeatColumn;
use har_platform_api::error::Error;

use glam;
use log::{debug, error, info};
use serde_json::Value;

fn convert_f64_array_to_f32_vec(value: &Value) -> Result<Vec<f32>, Error> {
    if !value.is_array() {
        return Err(Error::Msg(format!("A given parameter is not an array.")));
    }

    let mut result = Vec::new();
    for (_, v) in value.as_array().iter().enumerate() {
        for val in v.iter() {
            if !val.is_f64() {
                info!("{} is not a valid value, ignored.", val);
                continue;
            }

            match val.as_f64() {
                Some(v) => result.push(v as f32),
                None => info!(""),
            }
        }
    }

    Ok(result)
}

fn convert_to_area(value: &Value) -> CameraExteriorSceneArea {
    match value.as_str().unwrap() {
        "front" => CameraExteriorSceneArea::Front,
        "rear" => CameraExteriorSceneArea::Rear,
        "left" => CameraExteriorSceneArea::Left,
        "right" => CameraExteriorSceneArea::Right,
        _ => CameraExteriorSceneArea::Other,
    }
}

fn convert_to_seatcolumn(value: &Value) -> SeatColumn {
    match value.as_str().unwrap() {
        "left" => SeatColumn::Left,
        "right" => SeatColumn::Right,
        _ => SeatColumn::Center,
    }
}

fn get_width_and_height(value: &Value) -> Result<glam::Vec2, Error> {
    let width = value.get("width");
    let height = value.get("height");
    if width.is_none() || height.is_none() {
        return Err(Error::Msg(format!("Either \"width\" or \"height\" is missing.")));
    }

    Ok(glam::Vec2::new(
        width.unwrap().as_i64().unwrap() as f32,
        height.unwrap().as_i64().unwrap() as f32,
    ))
}

fn get_framerate(value: &Value) -> f32 {
    let fps = value.get("framerate");
    match fps {
        Some(raw_value) => match raw_value.as_f64() {
            Some(v) => v as f32,
            None => 0.0,
        },
        None => 0.0,
    }
}

fn get_color_format(value: &Value) -> CameraColorFormat {
    match value.get("format") {
        Some(v) => {
            if let Some(v) = v.as_str() {
                match v {
                    "ARGB32" => CameraColorFormat::ARGB32,
                    "ABGR32" => CameraColorFormat::ABGR32,
                    "RGBA32" => CameraColorFormat::RGBA32,
                    "YUY2" => CameraColorFormat::YUY2,
                    "UYVY" => CameraColorFormat::UYVY,
                    "NV12" => CameraColorFormat::NV12,
                    "NV21" => CameraColorFormat::NV21,
                    "YV12" => CameraColorFormat::YV12,
                    _ => CameraColorFormat::RGBA32,
                }
            } else {
                error!("Output format is not in a valid format; RGBA32 is assumed.");
                CameraColorFormat::RGBA32
            }
        }
        None => {
            debug!("Output format is not set; RGBA32 is assumed.");
            CameraColorFormat::RGBA32
        }
    }
}

fn get_rect(value: &Value) -> Result<Rect, Error> {
    let top = value.get("top");
    let left = value.get("left");
    let width = value.get("width");
    let height = value.get("height");
    if top.is_none() || left.is_none() || width.is_none() || height.is_none() {
        return Err(Error::Msg(format!(
            "Either \"top\", \"left\", \"width\" or \"height\" is missing."
        )));
    }

    Ok(Rect::new(
        glam::Vec2::new(
            left.unwrap().as_i64().unwrap() as f32,
            top.unwrap().as_i64().unwrap() as f32,
        ),
        glam::Vec2::new(
            width.unwrap().as_i64().unwrap() as f32,
            height.unwrap().as_i64().unwrap() as f32,
        ),
    ))
}

fn build_distortion_model(
    model: &Value,
    coefficients: &Value,
) -> Result<CameraLensDistortionModel, Error> {
    match model.as_str().unwrap() {
        "polynomial" => {
            let k1 = coefficients.get("k1").unwrap().as_f64().unwrap() as f32;
            let k2 = coefficients.get("k2").unwrap().as_f64().unwrap() as f32;
            let k3 = coefficients.get("k3").unwrap().as_f64().unwrap() as f32;
            let k4 = coefficients.get("k4").unwrap().as_f64().unwrap() as f32;
            let k5 = coefficients.get("k5").unwrap().as_f64().unwrap() as f32;
            let p1 = coefficients.get("p1").unwrap().as_f64().unwrap() as f32;
            let p2 = coefficients.get("p2").unwrap().as_f64().unwrap() as f32;

            Ok(CameraLensDistortionModel::Polynomial(PolynomialLensDistortionModel::<f32> {
                k1,
                k2,
                k3,
                k4,
                k5,
                p1,
                p2,
            }))
        }
        "fisheye" => {
            let k1 = coefficients.get("k1").unwrap().as_f64().unwrap() as f32;
            let k2 = coefficients.get("k2").unwrap().as_f64().unwrap() as f32;
            let k3 = coefficients.get("k3").unwrap().as_f64().unwrap() as f32;
            let k4 = coefficients.get("k4").unwrap().as_f64().unwrap() as f32;
            let k5 = coefficients.get("k5").unwrap().as_f64().unwrap() as f32;

            Ok(CameraLensDistortionModel::Fisheye(FisheyeLensDistortionModel::<f32> {
                k1,
                k2,
                k3,
                k4,
                k5,
            }))
        }
        _ => Err(Error::Msg(format!("Unknown distortion model: {}.", model))),
    }
}

pub fn build_camera_characteristics(
    key: &String,
    value: &Value,
) -> Result<CameraCharacteristics, Error> {
    match key.as_str() {
        "location" => match value.get("location") {
            Some(v) => {
                if !v.is_string() {
                    return Err(Error::Msg(format!("{} is invalid for {}.", key, v)));
                }

                match v.as_str().unwrap() {
                    "exterior" => {
                        let area = value.get("area");
                        if area.is_none() {
                            return Err(Error::Msg(format!("\"area\" is required for {}.", key)));
                        }

                        Ok(CameraCharacteristics::Location(CameraLocation::Exterior(
                            convert_to_area(area.unwrap()),
                        )))
                    }
                    "interior" => Ok(CameraCharacteristics::Location(CameraLocation::Interior)),
                    "extra" => {
                        let area = value.get("area");
                        if area.is_none() {
                            return Err(Error::Msg(format!("\"area\" is required for {}.", key)));
                        }

                        Ok(CameraCharacteristics::Location(CameraLocation::Extra(convert_to_area(
                            area.unwrap(),
                        ))))
                    }
                    _ => Err(Error::Msg(format!(""))),
                }
            }
            None => Err(Error::Msg(format!(""))),
        },
        "facing" => match value.get("location") {
            Some(v) => {
                if !v.is_string() {
                    return Err(Error::Msg(format!("{} is invalid for {}.", key, v)));
                }

                match v.as_str().unwrap() {
                    "exterior" => {
                        let scene = value.get("scene");
                        if scene.is_none() {
                            return Err(Error::Msg(format!("\"scene\" is required for {}.", key)));
                        }

                        Ok(CameraCharacteristics::LensFacing(CameraLensFacing::Exterior(
                            convert_to_area(scene.unwrap()),
                        )))
                    }
                    "interior" => {
                        let row = value.get("row");
                        let col = value.get("col");
                        if row.is_none() || col.is_none() {
                            return Err(Error::Msg(format!(
                                "\"row\" and \"col\" area required for {}.",
                                key
                            )));
                        }

                        Ok(CameraCharacteristics::LensFacing(CameraLensFacing::Interior(
                            row.unwrap().as_i64().unwrap() as i32,
                            convert_to_seatcolumn(col.unwrap()),
                        )))
                    }
                    "extra" => {
                        let scene = value.get("scene");
                        if scene.is_none() {
                            return Err(Error::Msg(format!("\"scene\" is required for {}.", key)));
                        }

                        Ok(CameraCharacteristics::LensFacing(CameraLensFacing::Extra(
                            convert_to_area(scene.unwrap()),
                        )))
                    }
                    _ => Err(Error::Msg(format!(""))),
                }
            }
            None => Err(Error::Msg(format!(""))),
        },
        "apertures" => match convert_f64_array_to_f32_vec(value) {
            Ok(v) => Ok(CameraCharacteristics::LensInfoAvailableapertures(v)),
            Err(e) => Err(e),
        },
        "focal_lengths" => match convert_f64_array_to_f32_vec(value) {
            Ok(v) => Ok(CameraCharacteristics::LensInfoAvailableFocalLength(v)),
            Err(e) => Err(e),
        },
        "optical_stabilization" => {
            if !value.is_boolean() {
                return Err(Error::Msg(format!("{} must have a boolean value.", key)));
            }

            Ok(CameraCharacteristics::LensInfoAvailableOpticalStabilization(
                value.as_bool().unwrap(),
            ))
        }
        "fov" => {
            if !value.is_f64() {
                return Err(Error::Msg(format!("{} must contain a float value.", key)));
            }

            Ok(CameraCharacteristics::LensFieldOfView(value.as_f64().unwrap() as f32))
        }
        "intrinsic" => {
            let fx = value.get("fx").unwrap();
            let fy = value.get("fy").unwrap();
            let cx = value.get("cx").unwrap();
            let cy = value.get("cy").unwrap();
            let s = value.get("s").unwrap();

            if !fx.is_f64() || !fy.is_f64() || !cx.is_f64() || !cy.is_f64() || !s.is_f64() {
                return Err(Error::Msg(format!(
                    "One or more necessary fields are not in the f64 type."
                )));
            }

            Ok(CameraCharacteristics::LensIntrinsicCalibration(CameraIntrinsicParameters::<f32> {
                fx: fx.as_f64().unwrap() as f32,
                fy: fy.as_f64().unwrap() as f32,
                cx: cx.as_f64().unwrap() as f32,
                cy: cy.as_f64().unwrap() as f32,
                skew: s.as_f64().unwrap() as f32,
            }))
        }
        "pose_rotation" => {
            let x = value.get("x").unwrap();
            let y = value.get("y").unwrap();
            let z = value.get("z").unwrap();
            let w = value.get("w").unwrap();

            if !x.is_f64() || !y.is_f64() || !z.is_f64() || !w.is_f64() {
                return Err(Error::Msg(format!(
                    "One or more necessary fields are not in the f64 type."
                )));
            }

            let quaternion = glam::Quat::from_xyzw(
                x.as_f64().unwrap() as f32,
                y.as_f64().unwrap() as f32,
                z.as_f64().unwrap() as f32,
                w.as_f64().unwrap() as f32,
            );
            Ok(CameraCharacteristics::LensPoseRotation(quaternion))
        }
        "pose_translation" => {
            let x = value.get("x").unwrap();
            let y = value.get("y").unwrap();
            let z = value.get("z").unwrap();

            if !x.is_f64() || !y.is_f64() || !z.is_f64() {
                return Err(Error::Msg(format!(
                    "One or more necessary fields are not in the f64 type."
                )));
            }

            Ok(CameraCharacteristics::LensPoseTranslation(glam::Mat4::from_translation(
                glam::Vec3::new(
                    x.as_f64().unwrap() as f32,
                    y.as_f64().unwrap() as f32,
                    z.as_f64().unwrap() as f32,
                ),
            )))
        }
        "distortion" => {
            let model = value.get("model").unwrap();
            let coefficients = value.get("coefficients").unwrap();

            if !model.is_string() || !coefficients.is_object() {
                return Err(Error::Msg(format!(
                    "One or more necessary fields are not in their correct formats."
                )));
            }

            match build_distortion_model(model, coefficients) {
                Ok(v) => Ok(CameraCharacteristics::LensDistortion(v)),
                Err(e) => Err(e),
            }
        }
        "sensor_physical_size" => match get_width_and_height(value) {
            Ok(v) => Ok(CameraCharacteristics::SensorInfoPhysicalSize(v)),
            Err(e) => Err(e),
        },
        "sensor_pixel_array_size" => match get_width_and_height(value) {
            Ok(v) => Ok(CameraCharacteristics::SensorInfoPixelArraySize(v)),
            Err(e) => Err(e),
        },
        "sensor_active_array_size" => match get_rect(value) {
            Ok(v) => Ok(CameraCharacteristics::SensorInfoActiveArraySize(v)),
            Err(e) => Err(e),
        },
        "sensor_precorrection_active_array_size" => match get_rect(value) {
            Ok(v) => Ok(CameraCharacteristics::SensorInfoPreCorrectionActiveArraySize(v)),
            Err(e) => Err(e),
        },
        "orientation" => {
            if !value.is_i64() {
                return Err(Error::Msg(format!(
                    "\"orientation\" field expects to have 32-bit integer value."
                )));
            }

            let orientation = match value.as_i64().unwrap() {
                90 => Orientation::Orientation90,
                180 => Orientation::Orientation180,
                270 => Orientation::Orientation270,
                _ => Orientation::Orientation0,
            };
            Ok(CameraCharacteristics::SensorOrientation(orientation))
        }
        "available_streams" => {
            if !value.is_array() {
                return Err(Error::Msg(format!(
                    "\"available_streams\" field expects to have an array of output resolutions."
                )));
            }

            let mut result = Vec::new();
            for (_, entry) in value.as_array().unwrap().iter().enumerate() {
                let (width, height) = match get_width_and_height(entry) {
                    Ok(v) => (v.x as usize, v.y as usize),
                    Err(_) => {
                        info!("{} is ignored.", entry);
                        continue;
                    }
                };
                let frame_rate: u32 = get_framerate(entry).round() as u32;
                let format = get_color_format(entry);

                result.push(CameraStreamConfiguration {
                    width,
                    height,
                    frame_rate: FrameRate::new(frame_rate, 1),
                    format,
                });
            }
            Ok(CameraCharacteristics::SupportedStreamConfigurations(result))
        }
        _ => Err(Error::Msg(format!("Unknown field {} is ignored.", key.as_str()))),
    }
}

pub fn build_camera_parameters(
    key: &String,
    value: &Value,
) -> Result<(CameraParameter, CameraParameterRange, i32), Error> {
    match key.as_str() {
        "brightness" => {
            let range = CameraParameterRange {
                min: value.get("min").unwrap().as_i64().unwrap() as i32,
                max: value.get("max").unwrap().as_i64().unwrap() as i32,
                step: value.get("step").unwrap().as_i64().unwrap() as i32,
            };
            let default = value.get("default").unwrap().as_i64().unwrap() as i32;
            Ok((CameraParameter::Brightness, range, default))
        }
        "gamma" => {
            let range = CameraParameterRange {
                min: value.get("min").unwrap().as_i64().unwrap() as i32,
                max: value.get("max").unwrap().as_i64().unwrap() as i32,
                step: value.get("step").unwrap().as_i64().unwrap() as i32,
            };
            let default = value.get("default").unwrap().as_i64().unwrap() as i32;
            Ok((CameraParameter::Gamma, range, default))
        }
        _ => Err(Error::Msg(format!("{} is not processed.", key.as_str()))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use har_platform_api::camera::CameraCharacteristics::{LensFacing, Location};
    use har_platform_api::camera::*;

    use super::build_camera_characteristics;

    fn find_camera_parameter(
        params: &Vec<CameraCharacteristics>,
        target: CameraCharacteristics,
    ) -> Option<CameraCharacteristics> {
        for (_, entry) in params.iter().enumerate() {
            if std::mem::discriminant(entry) == std::mem::discriminant(&target) {
                return Some(entry.clone());
            }
        }

        None
    }

    #[test]
    fn verify_camera_exterior_location() {
        let data = r#"
            {
                "location": {
                    "location": "exterior",
                    "area": "rear"
                }
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        if let Some(found) = find_camera_parameter(
            &attrs,
            Location(CameraLocation::Exterior(CameraExteriorSceneArea::Rear)),
        ) {
            match found {
                Location(loc) => match loc {
                    CameraLocation::Exterior(area) => match area {
                        CameraExteriorSceneArea::Rear => {}
                        _ => assert!(false, "Unexpected exterior scene area is found."),
                    },
                    _ => assert!(false, "Incorrect location is found."),
                },
                _ => assert!(false, "Unexpected characteristic is found."),
            }
        } else {
            assert!(false, "Failed to find the location.");
        }
    }

    #[test]
    fn verify_camera_interior_location() {
        let data = r#"
            {
                "location": {
                    "location": "interior"
                }
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        if let Some(found) = find_camera_parameter(&attrs, Location(CameraLocation::Interior)) {
            match found {
                Location(loc) => match loc {
                    CameraLocation::Interior => {}
                    _ => assert!(false, "Incorrect location is found."),
                },
                _ => assert!(false, "Unexpected characteristic is found."),
            }
        } else {
            assert!(false, "Failed to find the location.");
        }
    }

    #[test]
    fn verify_exterior_lens_facing() {
        let data = r#"
            {
                "facing": {
                    "location": "exterior",
                    "scene": "rear"
                }
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        if let Some(found) = find_camera_parameter(
            &attrs,
            LensFacing(CameraLensFacing::Exterior(CameraExteriorSceneArea::Rear)),
        ) {
            match found {
                LensFacing(loc) => match loc {
                    CameraLensFacing::Exterior(area) => match area {
                        CameraExteriorSceneArea::Rear => {}
                        _ => assert!(false, "Unexpected exterior scene area is found."),
                    },
                    _ => assert!(false, "Incorrect lens facing direction is found."),
                },
                _ => assert!(false, "Unexpected characteristic is found."),
            }
        } else {
            assert!(false, "Failed to find the location.");
        }
    }

    #[test]
    fn verify_interior_lens_facing() {
        let data = r#"
            {
                "facing": {
                    "location": "interior",
                    "row": 2,
                    "col": "center"
                }
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        if let Some(found) = find_camera_parameter(
            &attrs,
            LensFacing(CameraLensFacing::Interior(2, SeatColumn::Center)),
        ) {
            match found {
                LensFacing(loc) => match loc {
                    CameraLensFacing::Interior(row, col) => {
                        assert!(row == 2, "Incorrect row {} is found.", row);
                        match col {
                            SeatColumn::Center => {}
                            _ => assert!(false, "Unexpected seat column is found."),
                        }
                    }
                    _ => assert!(false, "Incorrect lens facing direction is found."),
                },
                _ => assert!(false, "Unexpected characteristic is found."),
            }
        } else {
            assert!(false, "Failed to find the location.");
        }
    }

    #[test]
    fn verify_camera_calibration() {
        let data = r#"
            {
                "intrinsic": {
                    "fx": 350.0,
                    "fy": 175.0,
                    "cx": 950.0,
                    "cy": 540.0,
                    "s": 0.0
                },
                "pose_rotation": {
                    "x": 0.0,
                    "y": 1.0,
                    "z": 2.0,
                    "w": 3.0
                },
                "pose_translation": {
                    "x": 0.0,
                    "y": 1.0,
                    "z": 2.0
                },
                "distortion": {
                    "model": "fisheye",
                    "coefficients": {
                        "k1": 0.0,
                        "k2": 1.0,
                        "k3": 2.0,
                        "k4": 3.0,
                        "k5": 4.0
                    }
                },
                "fov": 179.0
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        for (_, entry) in attrs.iter().enumerate() {
            match entry {
                CameraCharacteristics::LensIntrinsicCalibration(v) => {
                    assert!(
                        v.fx == 350.0
                            && v.fy == 175.0
                            && v.cx == 950.0
                            && v.cy == 540.0
                            && v.skew == 0.0,
                        "Incorrect intrinsic parameter {:?} is found.",
                        v
                    );
                }
                CameraCharacteristics::LensPoseRotation(v) => {
                    let arr = v.to_array();
                    assert!(
                        arr[0] == 0.0 && arr[1] == 1.0 && arr[2] == 2.0 && arr[3] == 3.0,
                        "Incorrect rotation parameter is found."
                    );
                }
                CameraCharacteristics::LensPoseTranslation(v) => {
                    // Verify a given translation by applying it to the unit vector.
                    let point = v.transform_point3(glam::Vec3::new(1.0, 1.0, 1.0));
                    assert!(
                        point.x == 1.0 && point.y == 2.0 && point.z == 3.0,
                        "Incorrect translation parameter is found."
                    );
                }
                CameraCharacteristics::LensDistortion(model) => match model {
                    CameraLensDistortionModel::Fisheye(v) => {
                        assert!(
                            v.k1 == 0.0 && v.k2 == 1.0 && v.k3 == 2.0 && v.k4 == 3.0 && v.k5 == 4.0,
                            "Incorrect distortion model parameter is found."
                        );
                    }
                    _ => assert!(false, "Unexpected distortion model type is found."),
                },
                CameraCharacteristics::LensFieldOfView(v) => {
                    assert!(*v == 179.0, "Unexpected fov value {} is found.", v)
                }
                _ => assert!(false, "Unexpected characteristic is found."),
            };
        }
    }

    #[test]
    fn verify_sensor_info() {
        let data = r#"
            {
                "sensor_physical_size": {
                    "width": 192,
                    "height": 108
                },
                "sensor_pixel_array_size": {
                    "width": 920,
                    "height": 80
                },
                "sensor_active_array_size": {
                    "top": 5,
                    "left": 6,
                    "width": 190,
                    "height": 100
                },
                "sensor_precorrection_active_array_size": {
                    "top": 10,
                    "left": 15,
                    "width": 120,
                    "height": 180
                }
            }
        "#;

        let v: Value = serde_json::from_str(data).unwrap();
        let mut attrs = Vec::new();
        for (k, v) in v.as_object().unwrap().into_iter() {
            match build_camera_characteristics(k, v) {
                Ok(v) => attrs.push(v),
                Err(_) => assert!(false, "Failed to process (k, v) = ({}, {}).", k, v),
            }
        }

        for (_, entry) in attrs.iter().enumerate() {
            match entry {
                CameraCharacteristics::SensorInfoActiveArraySize(v) => {
                    let position = v.get_position();
                    assert!(
                        position.x == 6.0
                            && position.y == 5.0
                            && v.width() == 190.0
                            && v.height() == 100.0,
                        "Unexpected size {:?} is found.",
                        v
                    )
                }
                CameraCharacteristics::SensorInfoPhysicalSize(v) => {
                    assert!(v.x == 192.0 && v.y == 108.0, "Unexpected size {:?} is found.", v)
                }
                CameraCharacteristics::SensorInfoPixelArraySize(v) => {
                    assert!(v.x == 920.0 && v.y == 80.0, "Unexpected size {:?} is found.", v)
                }
                CameraCharacteristics::SensorInfoPreCorrectionActiveArraySize(v) => {
                    let position = v.get_position();
                    assert!(
                        position.x == 15.0
                            && position.y == 10.0
                            && v.width() == 120.0
                            && v.height() == 180.0,
                        "Unexpected size {:?} is found.",
                        v
                    )
                }
                _ => assert!(false, "Unexpected characteristic is found."),
            };
        }
    }
}
