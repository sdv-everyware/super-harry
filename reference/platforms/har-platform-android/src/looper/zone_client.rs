/*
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

//! The display of a client build: a zone of a HAR master, not a display of its own.
//!
//! A looper built with the "client" feature draws for another process, the master, which owns
//! the screen. What the looper calls a display is then a node of the master's document. The
//! display parameters name it and say how to reach the master.
//!
//! This file is also the root of a test crate of its own (see Android.bp), so that the
//! parameters are tested on the host, where the looper itself does not build. So nothing here
//! names another module of the library.

use har_platform_api::graphics::HarWaylandSurfaceContextId;
use har_platform_api::looper::{DisplayId, LooperOptions};

/// The render node a client allocates its buffers on when the parameters name none.
const DEFAULT_RENDER_NODE: &str = "/dev/dri/renderD128";

/// The context of a client's display, from its display parameters:
/// - "zone_tag": the tag of the master's node that shows the display. Without it "#zone/N" for
///   display N, so a client with one display needs no parameter.
/// - "wayland_socket": the master's socket. Without it the context takes `$WAYLAND_DISPLAY`.
/// - "render_node": the DRM render node for the buffers. Without it `DEFAULT_RENDER_NODE`.
///
/// The size is the one asked for; the master may configure another.
pub(crate) fn zone_context_id(
    display_id: DisplayId,
    options: &LooperOptions,
) -> HarWaylandSurfaceContextId {
    let param = |name: &str| options.display_params.get(name).cloned();
    HarWaylandSurfaceContextId {
        socket: param("wayland_socket"),
        tag: param("zone_tag").unwrap_or_else(|| format!("#zone/{display_id}")),
        render_node: param("render_node").unwrap_or_else(|| DEFAULT_RENDER_NODE.to_string()),
        width: options.width,
        height: options.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn options(params: &[(&str, &str)]) -> LooperOptions {
        LooperOptions {
            display_id: Some(DisplayId::new(3)),
            display_params: params
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect::<HashMap<_, _>>(),
            width: 640,
            height: 480,
            dpi: 160.0,
            root_node_id: "#root".to_string(),
            take_screenshots: false,
            driverui_health_node_id: String::new(),
        }
    }

    #[test]
    fn test_a_client_display_is_the_zone_its_parameters_name() {
        let id = zone_context_id(
            DisplayId::new(3),
            &options(&[
                ("zone_tag", "#zone/camera"),
                ("wayland_socket", "/run/har/har-display"),
                ("render_node", "/dev/dri/renderD129"),
            ]),
        );
        assert_eq!(
            id,
            HarWaylandSurfaceContextId {
                socket: Some("/run/har/har-display".to_string()),
                tag: "#zone/camera".to_string(),
                render_node: "/dev/dri/renderD129".to_string(),
                width: 640,
                height: 480,
            }
        );
    }

    #[test]
    fn test_a_client_display_without_parameters_is_the_zone_of_its_number() {
        let id = zone_context_id(DisplayId::new(3), &options(&[]));
        assert_eq!(id.tag, "#zone/3");
        // The context then asks the environment for the socket.
        assert_eq!(id.socket, None);
        assert_eq!(id.render_node, "/dev/dri/renderD128");
    }

    #[test]
    fn test_a_client_display_takes_nothing_from_the_parameters_of_a_display_of_its_own() {
        // What the default build reads to find a connector means nothing to a client.
        let id = zone_context_id(
            DisplayId::new(3),
            &options(&[("path", "/dev/dri/card0"), ("interface_id", "1"), ("z_order", "2")]),
        );
        assert_eq!(id, zone_context_id(DisplayId::new(3), &options(&[])));
    }
}
