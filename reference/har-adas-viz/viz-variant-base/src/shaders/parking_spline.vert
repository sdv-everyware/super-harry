#version 300 es

layout(location = 0) in vec3 a_Position;
layout(location = 3) in vec2 a_TexCoord0;
layout(location = 5) in vec4 a_Color;
out vec4 v_Color;
out vec3 v_ModelPos;
out float v_IsGlow;

uniform mat4 u_ViewProjectionMatrix;
uniform mat4 u_ModelMatrix;

void main()
{
    vec4 worldPos = u_ModelMatrix * vec4(a_Position, 1.0);
    v_ModelPos = a_Position;
    v_IsGlow = a_TexCoord0.x;
    v_Color = a_Color;
    gl_Position = u_ViewProjectionMatrix * worldPos;
}
