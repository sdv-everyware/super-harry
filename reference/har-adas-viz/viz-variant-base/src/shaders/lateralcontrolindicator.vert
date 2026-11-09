#version 300 es

layout(location = 0) in vec3 a_Position;
layout(location = 5) in vec4 a_Color;

out vec4 v_Color;

uniform mat4 u_ViewProjectionMatrix;
uniform mat4 u_ModelMatrix;
uniform vec4 u_BaseColorFactor;

vec4 getPosition()
{
    vec4 pos = vec4(a_Position, 1.0);
    return pos;
}

void main()
{
    vec4 pos = u_ModelMatrix * getPosition();

    v_Color = u_BaseColorFactor;

    gl_Position = u_ViewProjectionMatrix * pos;
}
