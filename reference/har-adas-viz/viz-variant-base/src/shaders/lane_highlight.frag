#version 300 es
precision lowp float;

// Reuse the existing alpha factor as a view range value. We fade
// away the line starting at 4m from this distance.
uniform float u_AlphaFactor;

// Z locations where to start and end fading
uniform float u_FadeStart;
uniform float u_FadeEnd;
uniform float u_RearFadeStart;
uniform float u_RearFadeEnd;

in vec3 v_Position;
in vec4 v_Color;
out vec4 g_finalColor;


void main()
{
	float z_dist = abs(v_Position.z);
	float view_range_opacity = smoothstep(0.0, 4.0, u_AlphaFactor - z_dist);
	float front_color_fade_opacity = 1.0;
	if (z_dist > u_FadeStart) {
		front_color_fade_opacity = smoothstep(0.0, 1.0, (u_FadeEnd - z_dist) / (u_FadeEnd - u_FadeStart));
	}
	float rear_color_fade_opacity = 1.0;
	if (z_dist < u_RearFadeEnd) {
		rear_color_fade_opacity = smoothstep(0.0, 1.0, abs(u_RearFadeStart - z_dist) / abs(u_RearFadeEnd - u_RearFadeStart));
	}
	if (z_dist < u_RearFadeStart) {
		rear_color_fade_opacity = 0.0;
	}
	g_finalColor = v_Color * vec4(1, 1, 1, min(view_range_opacity, min(front_color_fade_opacity, rear_color_fade_opacity)));
}
