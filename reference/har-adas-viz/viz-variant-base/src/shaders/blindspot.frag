#version 300 es
precision lowp float;

in vec3 v_Position;
in vec4 v_Color;
layout(location = 0) out vec4 g_finalColor;

uniform float u_MinX;
uniform float u_MaxX;
uniform float u_MinZ;
uniform float u_MaxZ;

void main()
{
	float x_near = u_MinX;
	float x_far = u_MaxX;
	if (abs(u_MaxX) < abs(u_MinX)) {
		x_near = u_MaxX;
		x_far = u_MinX;
	}
	// Get the corner furthest into the screen and next closest to the car
	vec2 corner_near = vec2(x_near, u_MaxZ);
	// Get the corner furthest into the screen and next closest to the car
	vec2 corner_far = vec2(x_far, u_MinZ);
	// Opacity fades out as the point gets farther from the near corner
	vec2 pos = vec2(v_Position.x, v_Position.z);

	float dist = distance(pos, corner_near);
	float max_dist = abs(x_near - x_far);
	float opacity = mix(max_dist, 0.0, dist / max_dist) / max_dist;
	g_finalColor = v_Color * vec4(1, 1, 1, opacity);
}
