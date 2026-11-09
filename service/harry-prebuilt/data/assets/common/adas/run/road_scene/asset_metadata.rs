use viz_framework::model_reference::ModelReference;

/// Auto-generated enum of all available 3D models in the asset bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelId {
    /// Model: EGO
    /// - Dimensions: 2.20m (W) x 1.67m (H) x 4.14m (L)
    EGO,
    /// Model: Car
    /// - Dimensions: 2.13m (W) x 1.37m (H) x 4.94m (L)
    Car,
    /// Model: SUV
    /// - Dimensions: 2.06m (W) x 1.78m (H) x 4.84m (L)
    SUV,
    /// Model: Truck
    /// - Dimensions: 2.30m (W) x 2.99m (H) x 5.81m (L)
    Truck,
    /// Model: Pedestrian
    /// - Dimensions: 0.40m (W) x 1.42m (H) x 0.31m (L)
    Pedestrian,
    /// Model: Bicycle
    /// - Dimensions: 0.25m (W) x 0.16m (H) x 0.58m (L)
    Bicycle,
    /// Model: Motorcycle
    /// - Dimensions: 0.25m (W) x 0.16m (H) x 0.58m (L)
    Motorcycle,
    /// Model: PickupTruck
    /// - Dimensions: 1.89m (W) x 1.76m (H) x 5.34m (L)
    PickupTruck,
    /// Model: Unidentified
    /// - Dimensions: 2.10m (W) x 1.35m (H) x 4.87m (L)
    Unidentified,
    /// Model: RoadMarking_Bike
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 1.55m (L)
    RoadMarkingBike,
    /// Model: RoadMarking_BikeDetector
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 4.45m (L)
    RoadMarkingBikeDetector,
    /// Model: RoadMarking_HighOccupancyVehicle
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 4.17m (L)
    RoadMarkingHighOccupancyVehicle,
    /// Model: RoadMarking_MergeLeft
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 1.93m (L)
    RoadMarkingMergeLeft,
    /// Model: RoadMarking_MergeRight
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 1.93m (L)
    RoadMarkingMergeRight,
    /// Model: RoadMarking_RailroadCrossing
    /// - Dimensions: 1.50m (W) x 0.00m (H) x 3.40m (L)
    RoadMarkingRailroadCrossing,
    /// Model: RoadMarking_SpeedHump
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 0.80m (L)
    RoadMarkingSpeedHump,
    /// Model: RoadMarking_Straight
    /// - Dimensions: 0.80m (W) x 0.00m (H) x 1.71m (L)
    RoadMarkingStraight,
    /// Model: RoadMarking_StraightOrLeftTurn
    /// - Dimensions: 1.30m (W) x 0.00m (H) x 2.12m (L)
    RoadMarkingStraightOrLeftTurn,
    /// Model: RoadMarking_StraightOrRightTurn
    /// - Dimensions: 1.30m (W) x 0.00m (H) x 2.12m (L)
    RoadMarkingStraightOrRightTurn,
    /// Model: RoadMarking_LeftTurn
    /// - Dimensions: 1.30m (W) x 0.00m (H) x 1.52m (L)
    RoadMarkingLeftTurn,
    /// Model: RoadMarking_RightTurn
    /// - Dimensions: 1.30m (W) x 0.00m (H) x 1.52m (L)
    RoadMarkingRightTurn,
    /// Model: RoadMarking_Yield
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 2.29m (L)
    RoadMarkingYield,
    /// Model: RoadMarking_YieldLine
    /// - Dimensions: 1.20m (W) x 0.00m (H) x 2.29m (L)
    RoadMarkingYieldLine,
    /// Model: TrafficLight
    /// - Dimensions: 0.40m (W) x 0.74m (H) x 0.43m (L)
    TrafficLight,
    /// Model: TrafficLightRed
    /// - Dimensions: 0.40m (W) x 0.74m (H) x 0.43m (L)
    TrafficLightRed,
    /// Model: TrafficLightAmber
    /// - Dimensions: 0.40m (W) x 0.74m (H) x 0.43m (L)
    TrafficLightAmber,
    /// Model: TrafficLightGreen
    /// - Dimensions: 0.40m (W) x 0.74m (H) x 0.43m (L)
    TrafficLightGreen,
}

impl ModelReference for ModelId {
    fn index(&self) -> usize {
        match self {
            ModelId::EGO => 0,
            ModelId::Car => 1,
            ModelId::SUV => 2,
            ModelId::Truck => 3,
            ModelId::Pedestrian => 4,
            ModelId::Bicycle => 1,
            ModelId::Motorcycle => 1,
            ModelId::PickupTruck => 5,
            ModelId::Unidentified => 1,
            ModelId::RoadMarkingBike => 6,
            ModelId::RoadMarkingBikeDetector => 7,
            ModelId::RoadMarkingHighOccupancyVehicle => 8,
            ModelId::RoadMarkingMergeLeft => 9,
            ModelId::RoadMarkingMergeRight => 10,
            ModelId::RoadMarkingRailroadCrossing => 11,
            ModelId::RoadMarkingSpeedHump => 12,
            ModelId::RoadMarkingStraight => 13,
            ModelId::RoadMarkingStraightOrLeftTurn => 14,
            ModelId::RoadMarkingStraightOrRightTurn => 15,
            ModelId::RoadMarkingLeftTurn => 16,
            ModelId::RoadMarkingRightTurn => 17,
            ModelId::RoadMarkingYield => 18,
            ModelId::RoadMarkingYieldLine => 18,
            ModelId::TrafficLight => 19,
            ModelId::TrafficLightRed => 19,
            ModelId::TrafficLightAmber => 19,
            ModelId::TrafficLightGreen => 19,
        }
    }
}
