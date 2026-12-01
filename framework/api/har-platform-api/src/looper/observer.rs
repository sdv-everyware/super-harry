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

use display_list::DisplayListEntry;
use squoosh::drawable::bounds::Rect;

use crate::error::Error;
use crate::graphics::{Screenshot, TakeScreenshot};
use crate::looper::DisplayId;

use std::sync::mpsc::Sender;

/// A trait to implement to observe rendering.
pub trait RenderObserver {
    /// Returns a sender channel for transmitting `FrameMetadata`.
    ///
    /// This channel is used to send metadata about each rendered frame
    /// to an observer or processing pipeline.
    fn sender(&self) -> Sender<FrameMetadata>;
    /// Extracts frame metadata from the renderer and display list.
    ///
    /// # Arguments
    ///
    /// * `display_id`: The ID of the display the frame was rendered on.
    /// * `renderer`: The renderer used to render the frame.
    /// * `display_list`: The display list that was rendered.
    ///
    /// returns: FrameMetadata
    fn extract_data(
        display_id: DisplayId,
        renderer: &mut dyn TakeScreenshot,
        display_list: &[DisplayListEntry<'_>],
    ) -> FrameMetadata;
}

/// A simple implementation of the `RenderObserver` trait.
///
/// This observer captures a screenshot and view data for each frame.
pub struct SimpleRenderObserver {
    tx: Sender<FrameMetadata>,
}

/// Stores the name and bounding rectangle of a view within a frame.
#[derive(Clone, Debug)]
pub struct FrameViewData {
    /// The name of the view.
    pub name: Option<String>,
    /// The bounding rectangle of the view.
    pub bounds: Rect,
}

/// The metadata representing a single frame rendered.
pub struct FrameMetadata {
    /// The ID of the display this frame was rendered on.
    pub display_id: DisplayId,
    /// An optional screenshot of the rendered frame.
    pub screenshot: Option<Result<Screenshot, Error>>,
    /// An optional list of view data (name and bounds) for elements in the frame.
    pub display_list: Option<Vec<FrameViewData>>,
}

impl FrameMetadata {
    /// Retrieves the screenshot from the frame metadata.
    ///
    /// # Errors
    ///
    /// Returns an error if the screenshot is not available or if there was an error capturing it.
    pub fn get_screenshot(&self) -> Result<Screenshot, Error> {
        if let Some(Ok(screenshot)) = &self.screenshot {
            Ok(screenshot.clone())
        } else {
            Err(Error::Msg("Failed to fetch screenshot in frame metadata.".to_string()))
        }
    }
}

impl SimpleRenderObserver {
    /// Creates a new `SimpleRenderObserver`.
    ///
    /// # Arguments
    /// * `tx`: The sender channel to transmit `FrameMetadata`.
    pub fn new(tx: Sender<FrameMetadata>) -> Self {
        SimpleRenderObserver { tx }
    }
}

impl RenderObserver for SimpleRenderObserver {
    fn sender(&self) -> Sender<FrameMetadata> {
        self.tx.clone()
    }

    fn extract_data(
        display_id: DisplayId,
        renderer: &mut dyn TakeScreenshot,
        display_list: &[DisplayListEntry<'_>],
    ) -> FrameMetadata {
        // Screenshot returns a Result<screenshot, Error>
        // so we need to coerce into a Result<screenshot, Error> (i.e. use this crate's error)
        // TODO: Why is screenshot an Option<Result<Screenshot, Error>>. Why not Option<Screenshot> ?
        let screenshot = renderer.screenshot();
        FrameMetadata {
            display_id,
            screenshot: Some(screenshot),
            display_list: Some(
                display_list
                    .iter()
                    .filter_map(|item| {
                        Some(item.absolute_bounds).map(|bounds| FrameViewData {
                            name: item.name.as_ref().map(|n| n.to_string()),
                            bounds,
                        })
                    })
                    .collect(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;
    use crate::looper::DisplayId;
    use display_list::DisplayList;
    use display_list::DisplayListAppearance;
    use display_list::DisplayListEntry;
    use std::sync::mpsc;

    #[derive(Default)]
    struct TestRenderer {
        screenshot_result: Option<Result<Screenshot, Error>>,
    }
    impl TakeScreenshot for TestRenderer {
        fn screenshot(&mut self) -> Result<Screenshot, Error> {
            self.screenshot_result
                .take()
                .ok_or(Error::Msg("Screenshot already taken.".to_string()))?
        }
    }

    #[test]
    fn test_get_screenshot_success() {
        let screenshot = Screenshot { bytes: vec![0; 4], width: 1, height: 1 };
        let metadata = FrameMetadata {
            display_id: DisplayId::new(0),
            screenshot: Some(Ok(screenshot.clone())),
            display_list: None,
        };
        assert_eq!(metadata.get_screenshot().unwrap(), screenshot);
    }

    #[test]
    fn test_get_screenshot_error() {
        let metadata = FrameMetadata {
            display_id: DisplayId::new(0),
            screenshot: Some(Err(Error::Msg("capture failed".to_string()))),
            display_list: None,
        };
        assert!(metadata.get_screenshot().is_err());
    }

    #[test]
    fn test_get_screenshot_none() {
        let metadata =
            FrameMetadata { display_id: DisplayId::new(0), screenshot: None, display_list: None };
        assert!(metadata.get_screenshot().is_err());
    }

    #[test]
    fn test_simple_render_observer_new_and_sender() {
        let (tx, rx) = mpsc::channel();
        let observer = SimpleRenderObserver::new(tx);
        let sender = observer.sender();
        let metadata =
            FrameMetadata { display_id: DisplayId::new(0), screenshot: None, display_list: None };
        sender.send(metadata).unwrap();
        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn test_extract_data() {
        let display_id = DisplayId::new(0);
        let display_list = create_display_list();

        // Test success case
        let screenshot = Screenshot { bytes: vec![0; 4], width: 1, height: 1 };
        let mut renderer = TestRenderer { screenshot_result: Some(Ok(screenshot.clone())) };
        let metadata = SimpleRenderObserver::extract_data(display_id, &mut renderer, &display_list);
        assert_eq!(metadata.display_id, display_id);
        assert_eq!(metadata.get_screenshot().unwrap(), screenshot);
        let view_data = metadata.display_list.unwrap();
        assert_eq!(view_data.len(), 2);
        assert_eq!(view_data[0].name.as_ref().unwrap(), "view1");
        assert_eq!(view_data[0].bounds, Rect::new(0.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn test_etract_data_error_taking_screenshot() {
        let display_id = DisplayId::new(0);
        let display_list = create_display_list();
        // Test error case
        let mut renderer = TestRenderer {
            screenshot_result: Some(Err(Error::Msg("screenshot failed".to_string()))),
        };
        let metadata = SimpleRenderObserver::extract_data(display_id, &mut renderer, &display_list);
        assert!(metadata.get_screenshot().is_err());
    }

    fn create_display_list() -> DisplayList<'static> {
        let backing =
            Box::leak(vec![core::mem::MaybeUninit::new(0u8); 1024 * 1024].into_boxed_slice());
        let bump = Box::leak(Box::new(rustutils::bump::Bump::new_slice(backing)));
        let mut entries = bump.alloc_vec(2).unwrap();
        let _ = entries.push(DisplayListEntry {
            name: Some("view1".into()),
            bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            absolute_bounds: Rect::new(0.0, 0.0, 10.0, 10.0),
            appearance: DisplayListAppearance::Rect {
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                style: Default::default(),
            },
            interactive: false,
        });
        let _ = entries.push(DisplayListEntry {
            name: Some("view2".into()),
            bounds: Rect::new(20.0, 0.0, 100.0, 10.0),
            absolute_bounds: Rect::new(20.0, 0.0, 100.0, 10.0),
            appearance: DisplayListAppearance::Rect {
                rect: Rect::new(20.0, 0.0, 100.0, 10.0),
                style: Default::default(),
            },
            interactive: false,
        });
        DisplayList::new(entries)
    }
}
