# Ego Car Models
This directory contains various models that can be used as the ego car (that is, the car our system is installed inside). There are quite a few preparation and customization tasks that must be performed for a model to support all of the Driver Assistance Visualization's features.

## Wheels
The Driver Assistance Visualization can rotate wheels to show the movement of the car, and can steer the front wheels by rotating them about the y-axis.

For a model to support animated wheels, the components of each wheel (excluding brake calipers) should be contained in one node per wheel. These nodes should be named `tire_front_left`, `tire_front_right`, `tire_rear_left` and `tire_rear_right`. All transforms should have been applied to the wheels and to the parent nodes. The wheel node and its children should all have the same origin, in the center of the hub of that wheel.

## Paint
The main body of the car should have a material called `body_paint`. If the visualization has been told to use a custom body paint, then it will perform a material substitution on the `body_paint` material when rendering the ego car, causing the car's paint color to change.

## Ultrasonics (Parking Sensors)
The parking sensor visualization looks for specially named nodes to find the ultrasonic sensor positions and directions. Sensor position nodes should be named `ultrasonic_front_sX` or `ultrasonic_rear_sX` where `X` is the index of the sensor, starting from `1`. Additionally, there must be `ultrasonic_front_start` and `ultrasonic_front_end` (and the same for `rear`) defined to tell the visualization where to start and end the splines for the first and last sensors in each zone (front or rear).

In Blender, you can use an empty node created with `Add > Empty > Single Arrow` to show the direction of an ultrasonic sensor.

Currently the ultrasonic visualization supports up to 6 sensors in the front and rear zones.

## Great artists steal...
It's easiest to understand how to prepare a model for each of these by looking at one of the existing models that supports these features and seeing how it is set up.