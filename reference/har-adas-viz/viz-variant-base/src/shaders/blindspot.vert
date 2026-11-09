#version 300 es

layout(location = 0) in vec3 a_Position;
layout(location = 5) in vec4 a_Color;
out vec3 v_Position;
out vec4 v_Color;

uniform mat4 u_ViewProjectionMatrix;
uniform mat4 u_ModelMatrix;
uniform lowp float u_Opacity;
uniform lowp float u_SaturationFactor;

vec4 getPosition()
{
    vec4 pos = vec4(a_Position, 1.0);
    return pos;
}

void main()
{
    vec4 pos = u_ModelMatrix * getPosition();
    v_Position = vec3(pos.xyz) / pos.w;

    float luminance = dot(a_Color.rgb, vec3(0.299, 0.587, 0.114));
    v_Color = vec4(mix(vec3(luminance), a_Color.rgb, u_SaturationFactor), a_Color.a * u_Opacity);

    gl_Position = u_ViewProjectionMatrix * pos;
}
