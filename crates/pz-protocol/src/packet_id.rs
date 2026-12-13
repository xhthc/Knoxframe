use std::fmt;

/// Strongly-typed Build 42.22 packet identifier (`0..=302`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PacketId(u16);

impl PacketId {
    pub const COUNT: u16 = PACKET_NAMES.len() as u16;

    pub const CHECKSUM: Self = Self(0);
    pub const LOGIN: Self = Self(1);
    pub const LOGIN_QUEUE_REQUEST: Self = Self(2);
    pub const LOGIN_QUEUE_DONE: Self = Self(3);
    pub const LOAD_PLAYER_PROFILE: Self = Self(4);
    pub const CREATE_PLAYER: Self = Self(5);
    pub const PLAYER_CONNECT: Self = Self(6);
    pub const CONNECTED_PLAYER: Self = Self(7);
    pub const PLAYER_UPDATE_RELIABLE: Self = Self(12);
    pub const PLAYER_UPDATE_UNRELIABLE: Self = Self(13);
    pub const SERVER_MAP: Self = Self(39);
    pub const SENT_CHUNK: Self = Self(40);
    pub const REQUEST_ZIP_LIST: Self = Self(41);
    pub const REQUEST_DATA: Self = Self(43);
    pub const TIME_SYNC: Self = Self(100);
    pub const ACCESS_DENIED: Self = Self(102);
    pub const SYNC_CLOCK: Self = Self(106);
    pub const SANDBOX_OPTIONS: Self = Self(107);
    pub const META_DATA: Self = Self(110);
    pub const WORLD_MESSAGE: Self = Self(112);
    pub const KICKED: Self = Self(115);
    pub const PING: Self = Self(116);
    pub const SPAWN_REGION: Self = Self(117);
    pub const WORLD_MAP: Self = Self(119);
    pub const NET_TIMED_ACTION: Self = Self(122);
    pub const CLIMATE_MANAGER_PACKET: Self = Self(191);
    pub const FISHING_DATA: Self = Self(218);
    pub const RADIO_SERVER_DATA: Self = Self(294);
    pub const INIT_PLAYER_CHAT: Self = Self(269);
    pub const PLAYER_JOIN_CHAT: Self = Self(270);
    pub const CHAT_MESSAGE_FROM_PLAYER: Self = Self(272);
    pub const CHAT_MESSAGE_TO_PLAYER: Self = Self(273);
    pub const PLAYER_CONNECTED_TO_CHAT: Self = Self(277);

    #[must_use]
    pub const fn from_raw(raw: u16) -> Option<Self> {
        if raw < Self::COUNT {
            Some(Self(raw))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn raw(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        PACKET_NAMES[self.0 as usize]
    }
}

impl fmt::Debug for PacketId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PacketId({}:{})", self.0, self.name())
    }
}

impl fmt::Display for PacketId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.name(), self.0)
    }
}

/// Complete Build 42.22 (`3d39148846`) `PacketTypes$PacketType` ordinal table (303 entries).
const PACKET_NAMES: [&str; 303] = [
    "Checksum",
    "Login",
    "LoginQueueRequest",
    "LoginQueueDone",
    "LoadPlayerProfile",
    "CreatePlayer",
    "PlayerConnect",
    "ConnectedPlayer",
    "ConnectCoop",
    "ConnectedCoop",
    "GoogleAuthKey",
    "GoogleAuth",
    "GoogleAuthRequest",
    "PlayerUpdateReliable",
    "PlayerUpdateUnreliable",
    "PlayerDataRequest",
    "HumanVisual",
    "SyncClothing",
    "SyncVisuals",
    "Equip",
    "AddXPMultiplier",
    "HaloText",
    "PlayerDeath",
    "ChangeSafety",
    "BodyDamageUpdate",
    "GameCharacterAttachedItem",
    "VariableSync",
    "SyncPlayerStats",
    "SyncPlayerFields",
    "ForageItemFound",
    "ForageRequestZone",
    "ForagePool",
    "ForageSpot",
    "PlayerDropHeldItems",
    "ClothingWetness",
    "RequestMedicalCheck",
    "AcceptMedicalCheck",
    "RejectMedicalCheck",
    "HiddenAuthors",
    "ServerMap",
    "SentChunk",
    "RequestZipList",
    "NotRequiredInZip",
    "RequestData",
    "ChunkNotReady",
    "ZombieList",
    "ZombieSimulationUnreliable",
    "ZombieSimulationReliable",
    "ZombieSynchronizationUnreliable",
    "ZombieSynchronizationReliable",
    "ZombieDeleteOnClient",
    "ZombieRequest",
    "ZombieStagger",
    "ZombieDeath",
    "SlowFactor",
    "ZombieControl",
    "Thump",
    "ZombieFall",
    "AnimalCommand",
    "AnimalOwnership",
    "AnimalPacket",
    "AnimalUpdateReliable",
    "AnimalUpdateUnreliable",
    "AnimalEvent",
    "AnimalDeath",
    "AnimalTracks",
    "AddTrack",
    "ManageAnimalTrackOnWorldMap",
    "VehicleRequest",
    "VehicleFullUpdate",
    "VehicleUpdate",
    "VehiclePhysicsReliable",
    "VehiclePhysicsUnreliable",
    "VehicleTowingAttach",
    "VehicleTowingDetach",
    "VehicleTowingState",
    "VehicleRemove",
    "VehicleCollide",
    "VehiclePassengerPosition",
    "VehiclePassengerRequest",
    "VehiclePassengerResponse",
    "VehicleEnter",
    "VehicleExit",
    "VehicleSwitchSeat",
    "VehicleSoundAddVehicle",
    "VehicleSoundRemoveVehicle",
    "VehicleSoundUpdateVehicle",
    "State",
    "Helicopter",
    "SmashWindow",
    "EatFood",
    "Drink",
    "BurnCorpse",
    "SneezeCough",
    "AddBlood",
    "RemoveBlood",
    "WakeUpPlayer",
    "EatBody",
    "ReadAnnotedMap",
    "ZombieHelmetFalling",
    "TimeSync",
    "SetMultiplier",
    "AccessDenied",
    "StartPause",
    "StopPause",
    "PlayerTimeout",
    "SyncClock",
    "SandboxOptions",
    "ServerQuit",
    "MessageForAdmin",
    "MetaData",
    "MetaGrid",
    "WorldMessage",
    "ReceiveCommand",
    "ReloadOptions",
    "Kicked",
    "Ping",
    "SpawnRegion",
    "WorldMapPlayerPosition",
    "WorldMap",
    "ItemTransaction",
    "GeneralAction",
    "NetTimedAction",
    "BuildAction",
    "FishingAction",
    "AddInventoryItemToContainer",
    "RemoveInventoryItemFromContainer",
    "ReplaceInventoryItemInContainer",
    "SyncItemDelete",
    "AddItemToMap",
    "AddObjectToMap",
    "AddCorpseToMap",
    "RemoveItemFromSquare",
    "RemoveCorpseFromMap",
    "RequestItemsForContainer",
    "RemoveContestedItemsFromInventory",
    "ItemStats",
    "AddBrokenGlass",
    "AddExplosiveTrap",
    "SledgehammerDestroy",
    "SyncPlayerAlarmClock",
    "SyncWorldAlarmClock",
    "SyncExtendedPlacement",
    "SyncItemActivated",
    "GlobalObjects",
    "ReceiveModData",
    "ReceiveContainerModData",
    "GlobalModData",
    "GlobalModDataRequest",
    "SyncItemFields",
    "SyncItemModData",
    "SyncHandWeaponFields",
    "PlayerHit",
    "PlayerHitSquare",
    "PlayerHitObject",
    "PlayerHitVehicle",
    "PlayerHitZombie",
    "PlayerHitPlayer",
    "PlayerHitAnimal",
    "ZombieHitPlayer",
    "AnimalHitPlayer",
    "AnimalHitAnimal",
    "AnimalHitThumpable",
    "ZombieHitThumpable",
    "VehicleHitZombie",
    "VehicleHitPlayer",
    "VehicleHitAnimal",
    "PlayerDamage",
    "PlayerStats",
    "PlayerHealth",
    "PlayerInjuries",
    "PlayerEffects",
    "PlayerXp",
    "AttackCollisionCheckPacket",
    "PlayerEmptyShot",
    "PlayerSteppedOnGlass",
    "HitStatistic",
    "PlaySound",
    "RangedWeaponSound",
    "LoopedRangedWeaponSound",
    "WorldSoundPacket",
    "AddAmbient",
    "ZombieSound",
    "PlayWorldSound",
    "StopSound",
    "PlaySoundEveryPlayer",
    "Statistics",
    "ScoreboardUpdate",
    "Weather",
    "StartRain",
    "StopRain",
    "ClimateManagerPacket",
    "SyncPuddles",
    "IsoRegionServerPacket",
    "IsoRegionClientRequestFullUpdate",
    "SyncNonPvpZone",
    "SyncThumpable",
    "SyncIsoObject",
    "ClientCommand",
    "ObjectModData",
    "ObjectChange",
    "BloodSplatter",
    "ZombieDescriptors",
    "StartFire",
    "StopFire",
    "UpdateItemSprite",
    "SendCustomColor",
    "SyncCompost",
    "GetModData",
    "SyncPerks",
    "SyncEquippedRadioFreq",
    "UpdateOverlaySprite",
    "AddAlarm",
    "ChangeTextColor",
    "SyncCustomLightSettings",
    "ChunkObjectStateResponse",
    "ChunkObjectStateRequest",
    "StartFishSplash",
    "FishingData",
    "ToxicBuilding",
    "AddItemInInventory",
    "PlayerInventory",
    "ExtraInfo",
    "Teleport",
    "InvMngReqItem",
    "InvMngRemoveItem",
    "InvMngUpdateItem",
    "ChangePlayerStats",
    "NetworkUsers",
    "PVPEvents",
    "RequestNetworkUsers",
    "NetworkUserAction",
    "BanUnbanUserAction",
    "TeleportUserAction",
    "TeleportToHimUserAction",
    "Roles",
    "RequestRoles",
    "RolesEdit",
    "RequestUserLog",
    "AddUserlog",
    "RemoveUserlog",
    "AddWarningPoint",
    "ConstructedZone",
    "RegisterZone",
    "SyncZone",
    "FactionInvite",
    "FactionAccept",
    "FactionRemoveMember",
    "FactionChangeOwner",
    "FactionChangeTag",
    "FactionChangeTitle",
    "FactionDisband",
    "FactionCreate",
    "FactionSync",
    "FactionStats",
    "AddTicket",
    "ViewedTicket",
    "ViewTickets",
    "RemoveTicket",
    "ViewBannedIPs",
    "ViewBannedSteamIDs",
    "RequestTrading",
    "AcceptTrading",
    "RejectTrading",
    "TradingUIAddItem",
    "TradingUIRemoveItem",
    "TradingUIUpdateState",
    "WarStateSync",
    "WarSync",
    "InitPlayerChat",
    "PlayerJoinChat",
    "PlayerLeaveChat",
    "ChatMessageFromPlayer",
    "ChatMessageToPlayer",
    "PlayerStartPMChat",
    "AddChatTab",
    "RemoveChatTab",
    "PlayerConnectedToChat",
    "PlayerNotFound",
    "SafehouseInvite",
    "SafehouseAccept",
    "SafehouseChangeMember",
    "SafehouseChangeOwner",
    "SafehouseChangeRespawn",
    "SafehouseChangeTitle",
    "SafehouseRelease",
    "SafehouseClaim",
    "SafezoneClaim",
    "SafehouseSync",
    "PopmanDebugCommand",
    "ServerDebugInfo",
    "ServerLOS",
    "WaveSignal",
    "PlayerListensChannel",
    "RadioServerData",
    "RadioDeviceDataState",
    "RadioPostSilenceEvent",
    "SyncRadioData",
    "BodyPartSync",
    "DebugStory",
    "SendItemListNet",
    "GameEntity",
    "SyncEntityResource",
];
