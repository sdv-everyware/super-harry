#version 300 es
precision lowp float;

in vec4 v_Color;
in vec3 v_ModelPos;
in float v_IsGlow;
layout(location = 0) out vec4 g_finalColor;

uniform vec2 u_FrontPulseCenter;
uniform float u_FrontPulseRadius;
uniform vec2 u_RearPulseCenter;
uniform float u_RearPulseRadius;
uniform float u_PulseBackDist;
uniform float u_PulseFrontDist;
uniform float u_PulsePeak;
uniform float u_PulseDip;

float compute_pulse_factor(float d, float radius) {
    float x = d - radius;
    if (x < -u_PulseBackDist) return 1.0;
    if (x > u_PulseFrontDist * 2.0) return 1.0;

    if (x < 0.0) {
        return mix(1.0, u_PulsePeak, smoothstep(-u_PulseBackDist, 0.0, x));
    } else if (x < u_PulseFrontDist) {
        return mix(u_PulsePeak, u_PulseDip, smoothstep(0.0, u_PulseFrontDist, x));
    } else {
        return mix(u_PulseDip, 1.0, smoothstep(u_PulseFrontDist, u_PulseFrontDist * 2.0, x));
    }
}

void main()
{
    float d_front = distance(v_ModelPos.xz, u_FrontPulseCenter);
    float factor_front = compute_pulse_factor(d_front, u_FrontPulseRadius);

    float d_rear = distance(v_ModelPos.xz, u_RearPulseCenter);
    float factor_rear = compute_pulse_factor(d_rear, u_RearPulseRadius);

    // Use the one that deviates from 1.0 the most
    float factor = 1.0;
    if (abs(factor_front - 1.0) > abs(factor_rear - 1.0)) {
        factor = factor_front;
    } else {
        factor = factor_rear;
    }

    g_finalColor = v_Color;
    if (v_IsGlow > 0.5) {
        g_finalColor.a *= factor;
    }
}
