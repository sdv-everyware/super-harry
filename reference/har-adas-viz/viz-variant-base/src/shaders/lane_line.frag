#version 300 es
precision lowp float;

// Reuse the existing alpha factor as a view range value. We fade
// away the line starting at 4m from this distance.
uniform float u_AlphaCutoff;

uniform float u_RearFadeStart;
uniform float u_RearFadeEnd;

in vec3 v_Position;
in vec4 v_Color;
layout(location = 0) out vec4 g_finalColor;


void main()
{
	float view_range_opacity = smoothstep(0.0, 4.0, u_AlphaCutoff - abs(v_Position.z));

	float rear_color_fade_opacity = 1.0;
	if (abs(v_Position.z) < u_RearFadeEnd && abs(u_RearFadeEnd - u_RearFadeStart) > 0.001) {
		rear_color_fade_opacity = smoothstep(0.0, 1.0, abs(u_RearFadeStart - abs(v_Position.z)) / abs(u_RearFadeEnd - u_RearFadeStart));
	}
	if (abs(v_Position.z) < u_RearFadeStart) {
		rear_color_fade_opacity = 0.0;
	}

	g_finalColor = v_Color * vec4(1, 1, 1, min(view_range_opacity, rear_color_fade_opacity));
}
