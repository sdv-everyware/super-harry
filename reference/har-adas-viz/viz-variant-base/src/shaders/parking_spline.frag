#version 300 es
precision lowp float;

in vec4 v_Color;
layout(location = 0) out vec4 g_finalColor;


void main()
{
	g_finalColor = v_Color;
}
