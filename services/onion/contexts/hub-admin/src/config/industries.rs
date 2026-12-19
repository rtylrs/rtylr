use voxie_contracts::contracts::hub::config::v1::types as config;

pub fn industry_groups() -> Vec<config::IndustryGroup> {
    vec![
        config::IndustryGroup {
            category: "Food & Beverage".into(),
            types: vec![
                config::IndustryType {
                    slug: "restaurant".into(),
                    label: "Restaurant".into(),
                    icon: "🍽️".into(),
                },
                config::IndustryType {
                    slug: "cafe".into(),
                    label: "Café".into(),
                    icon: "☕".into(),
                },
                config::IndustryType {
                    slug: "bar".into(),
                    label: "Bar".into(),
                    icon: "🍺".into(),
                },
                config::IndustryType {
                    slug: "food_truck".into(),
                    label: "Food Truck".into(),
                    icon: "🚚".into(),
                },
                config::IndustryType {
                    slug: "bakery".into(),
                    label: "Bakery".into(),
                    icon: "🥐".into(),
                },
                config::IndustryType {
                    slug: "juice_bar".into(),
                    label: "Juice Bar".into(),
                    icon: "🥤".into(),
                },
                config::IndustryType {
                    slug: "catering".into(),
                    label: "Catering".into(),
                    icon: "🍱".into(),
                },
                config::IndustryType {
                    slug: "fast_food".into(),
                    label: "Fast Food".into(),
                    icon: "🍔".into(),
                },
                config::IndustryType {
                    slug: "pizzeria".into(),
                    label: "Pizzeria".into(),
                    icon: "🍕".into(),
                },
                config::IndustryType {
                    slug: "sushi".into(),
                    label: "Sushi Restaurant".into(),
                    icon: "🍣".into(),
                },
                config::IndustryType {
                    slug: "steakhouse".into(),
                    label: "Steakhouse".into(),
                    icon: "🥩".into(),
                },
                config::IndustryType {
                    slug: "seafood".into(),
                    label: "Seafood Restaurant".into(),
                    icon: "🦞".into(),
                },
                config::IndustryType {
                    slug: "vegetarian".into(),
                    label: "Vegetarian Restaurant".into(),
                    icon: "🥗".into(),
                },
                config::IndustryType {
                    slug: "vegan".into(),
                    label: "Vegan Restaurant".into(),
                    icon: "🌱".into(),
                },
                config::IndustryType {
                    slug: "buffet".into(),
                    label: "Buffet".into(),
                    icon: "🍛".into(),
                },
                config::IndustryType {
                    slug: "ice_cream".into(),
                    label: "Ice Cream Shop".into(),
                    icon: "🍦".into(),
                },
                config::IndustryType {
                    slug: "dessert".into(),
                    label: "Dessert Shop".into(),
                    icon: "🍰".into(),
                },
                config::IndustryType {
                    slug: "bubble_tea".into(),
                    label: "Bubble Tea".into(),
                    icon: "🧋".into(),
                },
                config::IndustryType {
                    slug: "brewery".into(),
                    label: "Brewery".into(),
                    icon: "🍻".into(),
                },
                config::IndustryType {
                    slug: "winery".into(),
                    label: "Winery".into(),
                    icon: "🍷".into(),
                },
                config::IndustryType {
                    slug: "distillery".into(),
                    label: "Distillery".into(),
                    icon: "🥃".into(),
                },
                config::IndustryType {
                    slug: "ghost_kitchen".into(),
                    label: "Ghost Kitchen".into(),
                    icon: "👻".into(),
                },
                config::IndustryType {
                    slug: "meal_prep".into(),
                    label: "Meal Prep".into(),
                    icon: "🥡".into(),
                },
                config::IndustryType {
                    slug: "food_delivery".into(),
                    label: "Food Delivery".into(),
                    icon: "🛵".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Retail".into(),
            types: vec![
                config::IndustryType {
                    slug: "retail_clothing".into(),
                    label: "Clothing Store".into(),
                    icon: "👗".into(),
                },
                config::IndustryType {
                    slug: "retail_grocery".into(),
                    label: "Grocery Store".into(),
                    icon: "🛒".into(),
                },
                config::IndustryType {
                    slug: "retail_pharmacy".into(),
                    label: "Pharmacy".into(),
                    icon: "💊".into(),
                },
                config::IndustryType {
                    slug: "retail_electronics".into(),
                    label: "Electronics Store".into(),
                    icon: "📱".into(),
                },
                config::IndustryType {
                    slug: "retail_gifts".into(),
                    label: "Gift Shop".into(),
                    icon: "🎁".into(),
                },
                config::IndustryType {
                    slug: "retail_books".into(),
                    label: "Bookstore".into(),
                    icon: "📚".into(),
                },
                config::IndustryType {
                    slug: "retail_jewelry".into(),
                    label: "Jewelry Store".into(),
                    icon: "💍".into(),
                },
                config::IndustryType {
                    slug: "retail_shoes".into(),
                    label: "Shoe Store".into(),
                    icon: "👟".into(),
                },
                config::IndustryType {
                    slug: "retail_sports".into(),
                    label: "Sports Store".into(),
                    icon: "⚽".into(),
                },
                config::IndustryType {
                    slug: "retail_furniture".into(),
                    label: "Furniture Store".into(),
                    icon: "🛋️".into(),
                },
                config::IndustryType {
                    slug: "retail_hardware".into(),
                    label: "Hardware Store".into(),
                    icon: "🔧".into(),
                },
                config::IndustryType {
                    slug: "retail_toys".into(),
                    label: "Toy Store".into(),
                    icon: "🧸".into(),
                },
                config::IndustryType {
                    slug: "retail_pets".into(),
                    label: "Pet Store".into(),
                    icon: "🐾".into(),
                },
                config::IndustryType {
                    slug: "retail_cosmetics".into(),
                    label: "Cosmetics Store".into(),
                    icon: "💄".into(),
                },
                config::IndustryType {
                    slug: "retail_flowers".into(),
                    label: "Flower Shop".into(),
                    icon: "💐".into(),
                },
                config::IndustryType {
                    slug: "retail_music".into(),
                    label: "Music Store".into(),
                    icon: "🎸".into(),
                },
                config::IndustryType {
                    slug: "retail_art".into(),
                    label: "Art Gallery & Shop".into(),
                    icon: "🎨".into(),
                },
                config::IndustryType {
                    slug: "retail_vintage".into(),
                    label: "Vintage & Thrift Store".into(),
                    icon: "🪣".into(),
                },
                config::IndustryType {
                    slug: "convenience_store".into(),
                    label: "Convenience Store".into(),
                    icon: "🏪".into(),
                },
                config::IndustryType {
                    slug: "supermarket".into(),
                    label: "Supermarket".into(),
                    icon: "🏬".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Health & Beauty".into(),
            types: vec![
                config::IndustryType {
                    slug: "hair_salon".into(),
                    label: "Hair Salon".into(),
                    icon: "💇".into(),
                },
                config::IndustryType {
                    slug: "barbershop".into(),
                    label: "Barbershop".into(),
                    icon: "💈".into(),
                },
                config::IndustryType {
                    slug: "spa".into(),
                    label: "Spa".into(),
                    icon: "🧖".into(),
                },
                config::IndustryType {
                    slug: "gym".into(),
                    label: "Gym & Fitness Center".into(),
                    icon: "🏋️".into(),
                },
                config::IndustryType {
                    slug: "nail_salon".into(),
                    label: "Nail Salon".into(),
                    icon: "💅".into(),
                },
                config::IndustryType {
                    slug: "medical_clinic".into(),
                    label: "Medical Clinic".into(),
                    icon: "🏥".into(),
                },
                config::IndustryType {
                    slug: "dental".into(),
                    label: "Dental Clinic".into(),
                    icon: "🦷".into(),
                },
                config::IndustryType {
                    slug: "optician".into(),
                    label: "Optician".into(),
                    icon: "👓".into(),
                },
                config::IndustryType {
                    slug: "physiotherapy".into(),
                    label: "Physiotherapy".into(),
                    icon: "🩺".into(),
                },
                config::IndustryType {
                    slug: "massage".into(),
                    label: "Massage Therapy".into(),
                    icon: "💆".into(),
                },
                config::IndustryType {
                    slug: "yoga".into(),
                    label: "Yoga Studio".into(),
                    icon: "🧘".into(),
                },
                config::IndustryType {
                    slug: "pilates".into(),
                    label: "Pilates Studio".into(),
                    icon: "🤸".into(),
                },
                config::IndustryType {
                    slug: "crossfit".into(),
                    label: "CrossFit Box".into(),
                    icon: "🏅".into(),
                },
                config::IndustryType {
                    slug: "martial_arts".into(),
                    label: "Martial Arts".into(),
                    icon: "🥋".into(),
                },
                config::IndustryType {
                    slug: "tattoo".into(),
                    label: "Tattoo Studio".into(),
                    icon: "🖊️".into(),
                },
                config::IndustryType {
                    slug: "piercing".into(),
                    label: "Piercing Studio".into(),
                    icon: "💎".into(),
                },
                config::IndustryType {
                    slug: "tanning".into(),
                    label: "Tanning Salon".into(),
                    icon: "☀️".into(),
                },
                config::IndustryType {
                    slug: "beauty_school".into(),
                    label: "Beauty School".into(),
                    icon: "🎓".into(),
                },
                config::IndustryType {
                    slug: "dermatology".into(),
                    label: "Dermatology".into(),
                    icon: "🧴".into(),
                },
                config::IndustryType {
                    slug: "cosmetic_surgery".into(),
                    label: "Cosmetic Surgery".into(),
                    icon: "✨".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Hospitality".into(),
            types: vec![
                config::IndustryType {
                    slug: "hotel".into(),
                    label: "Hotel".into(),
                    icon: "🏨".into(),
                },
                config::IndustryType {
                    slug: "hostel".into(),
                    label: "Hostel".into(),
                    icon: "🛏️".into(),
                },
                config::IndustryType {
                    slug: "resort".into(),
                    label: "Resort".into(),
                    icon: "🌴".into(),
                },
                config::IndustryType {
                    slug: "guesthouse".into(),
                    label: "Guesthouse".into(),
                    icon: "🏡".into(),
                },
                config::IndustryType {
                    slug: "motel".into(),
                    label: "Motel".into(),
                    icon: "🛣️".into(),
                },
                config::IndustryType {
                    slug: "serviced_apartment".into(),
                    label: "Serviced Apartment".into(),
                    icon: "🏢".into(),
                },
                config::IndustryType {
                    slug: "villa_rental".into(),
                    label: "Villa Rental".into(),
                    icon: "🏖️".into(),
                },
                config::IndustryType {
                    slug: "camping".into(),
                    label: "Camping & Glamping".into(),
                    icon: "⛺".into(),
                },
                config::IndustryType {
                    slug: "airbnb_management".into(),
                    label: "Short-Term Rental Management".into(),
                    icon: "🔑".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Professional Services".into(),
            types: vec![
                config::IndustryType {
                    slug: "law_firm".into(),
                    label: "Law Firm".into(),
                    icon: "⚖️".into(),
                },
                config::IndustryType {
                    slug: "accounting".into(),
                    label: "Accounting & Bookkeeping".into(),
                    icon: "📊".into(),
                },
                config::IndustryType {
                    slug: "consulting".into(),
                    label: "Business Consulting".into(),
                    icon: "💼".into(),
                },
                config::IndustryType {
                    slug: "marketing_agency".into(),
                    label: "Marketing Agency".into(),
                    icon: "📣".into(),
                },
                config::IndustryType {
                    slug: "pr_agency".into(),
                    label: "PR Agency".into(),
                    icon: "📰".into(),
                },
                config::IndustryType {
                    slug: "architecture".into(),
                    label: "Architecture Firm".into(),
                    icon: "🏛️".into(),
                },
                config::IndustryType {
                    slug: "engineering".into(),
                    label: "Engineering Firm".into(),
                    icon: "⚙️".into(),
                },
                config::IndustryType {
                    slug: "recruitment".into(),
                    label: "Recruitment Agency".into(),
                    icon: "🤝".into(),
                },
                config::IndustryType {
                    slug: "insurance".into(),
                    label: "Insurance Agency".into(),
                    icon: "🛡️".into(),
                },
                config::IndustryType {
                    slug: "financial_advisor".into(),
                    label: "Financial Advisor".into(),
                    icon: "💹".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Technology".into(),
            types: vec![
                config::IndustryType {
                    slug: "software_dev".into(),
                    label: "Software Development".into(),
                    icon: "💻".into(),
                },
                config::IndustryType {
                    slug: "it_support".into(),
                    label: "IT Support & Services".into(),
                    icon: "🖥️".into(),
                },
                config::IndustryType {
                    slug: "cybersecurity".into(),
                    label: "Cybersecurity".into(),
                    icon: "🔐".into(),
                },
                config::IndustryType {
                    slug: "data_analytics".into(),
                    label: "Data Analytics".into(),
                    icon: "📈".into(),
                },
                config::IndustryType {
                    slug: "ai_company".into(),
                    label: "AI Company".into(),
                    icon: "🤖".into(),
                },
                config::IndustryType {
                    slug: "web_design".into(),
                    label: "Web Design".into(),
                    icon: "🌐".into(),
                },
                config::IndustryType {
                    slug: "mobile_dev".into(),
                    label: "Mobile Development".into(),
                    icon: "📲".into(),
                },
                config::IndustryType {
                    slug: "game_dev".into(),
                    label: "Game Development".into(),
                    icon: "🎮".into(),
                },
                config::IndustryType {
                    slug: "saas".into(),
                    label: "SaaS".into(),
                    icon: "☁️".into(),
                },
                config::IndustryType {
                    slug: "cloud_services".into(),
                    label: "Cloud Services".into(),
                    icon: "🌩️".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Education".into(),
            types: vec![
                config::IndustryType {
                    slug: "school".into(),
                    label: "School".into(),
                    icon: "🏫".into(),
                },
                config::IndustryType {
                    slug: "university".into(),
                    label: "University & College".into(),
                    icon: "🎓".into(),
                },
                config::IndustryType {
                    slug: "tutoring".into(),
                    label: "Tutoring Center".into(),
                    icon: "📝".into(),
                },
                config::IndustryType {
                    slug: "language_school".into(),
                    label: "Language School".into(),
                    icon: "🗣️".into(),
                },
                config::IndustryType {
                    slug: "driving_school".into(),
                    label: "Driving School".into(),
                    icon: "🚗".into(),
                },
                config::IndustryType {
                    slug: "music_school".into(),
                    label: "Music School".into(),
                    icon: "🎵".into(),
                },
                config::IndustryType {
                    slug: "art_school".into(),
                    label: "Art School".into(),
                    icon: "🖼️".into(),
                },
                config::IndustryType {
                    slug: "cooking_class".into(),
                    label: "Cooking Class".into(),
                    icon: "👨‍🍳".into(),
                },
                config::IndustryType {
                    slug: "online_courses".into(),
                    label: "Online Courses".into(),
                    icon: "💡".into(),
                },
                config::IndustryType {
                    slug: "daycare".into(),
                    label: "Daycare & Childcare".into(),
                    icon: "👶".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Entertainment".into(),
            types: vec![
                config::IndustryType {
                    slug: "cinema".into(),
                    label: "Cinema".into(),
                    icon: "🎬".into(),
                },
                config::IndustryType {
                    slug: "theater".into(),
                    label: "Theater".into(),
                    icon: "🎭".into(),
                },
                config::IndustryType {
                    slug: "concert_venue".into(),
                    label: "Concert Venue".into(),
                    icon: "🎤".into(),
                },
                config::IndustryType {
                    slug: "nightclub".into(),
                    label: "Nightclub".into(),
                    icon: "🪩".into(),
                },
                config::IndustryType {
                    slug: "escape_room".into(),
                    label: "Escape Room".into(),
                    icon: "🔓".into(),
                },
                config::IndustryType {
                    slug: "gaming_cafe".into(),
                    label: "Gaming Café".into(),
                    icon: "🕹️".into(),
                },
                config::IndustryType {
                    slug: "bowling".into(),
                    label: "Bowling Alley".into(),
                    icon: "🎳".into(),
                },
                config::IndustryType {
                    slug: "paintball".into(),
                    label: "Paintball".into(),
                    icon: "🎯".into(),
                },
                config::IndustryType {
                    slug: "trampoline_park".into(),
                    label: "Trampoline Park".into(),
                    icon: "🤸".into(),
                },
                config::IndustryType {
                    slug: "amusement_park".into(),
                    label: "Amusement Park".into(),
                    icon: "🎡".into(),
                },
                config::IndustryType {
                    slug: "mini_golf".into(),
                    label: "Mini Golf".into(),
                    icon: "⛳".into(),
                },
                config::IndustryType {
                    slug: "go_kart".into(),
                    label: "Go-Kart Track".into(),
                    icon: "🏎️".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Transportation".into(),
            types: vec![
                config::IndustryType {
                    slug: "taxi".into(),
                    label: "Taxi Service".into(),
                    icon: "🚕".into(),
                },
                config::IndustryType {
                    slug: "rideshare".into(),
                    label: "Rideshare".into(),
                    icon: "🚖".into(),
                },
                config::IndustryType {
                    slug: "car_rental".into(),
                    label: "Car Rental".into(),
                    icon: "🚘".into(),
                },
                config::IndustryType {
                    slug: "trucking".into(),
                    label: "Trucking & Logistics".into(),
                    icon: "🚛".into(),
                },
                config::IndustryType {
                    slug: "moving_company".into(),
                    label: "Moving Company".into(),
                    icon: "📦".into(),
                },
                config::IndustryType {
                    slug: "courier".into(),
                    label: "Courier & Delivery".into(),
                    icon: "🛵".into(),
                },
                config::IndustryType {
                    slug: "bike_rental".into(),
                    label: "Bike & Scooter Rental".into(),
                    icon: "🚲".into(),
                },
                config::IndustryType {
                    slug: "travel_agency".into(),
                    label: "Travel Agency".into(),
                    icon: "✈️".into(),
                },
                config::IndustryType {
                    slug: "airline".into(),
                    label: "Airline".into(),
                    icon: "🛫".into(),
                },
                config::IndustryType {
                    slug: "shipping".into(),
                    label: "Shipping & Freight".into(),
                    icon: "🚢".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Finance".into(),
            types: vec![
                config::IndustryType {
                    slug: "bank".into(),
                    label: "Bank".into(),
                    icon: "🏦".into(),
                },
                config::IndustryType {
                    slug: "credit_union".into(),
                    label: "Credit Union".into(),
                    icon: "💳".into(),
                },
                config::IndustryType {
                    slug: "forex".into(),
                    label: "Forex Exchange".into(),
                    icon: "💱".into(),
                },
                config::IndustryType {
                    slug: "crypto_exchange".into(),
                    label: "Crypto Exchange".into(),
                    icon: "₿".into(),
                },
                config::IndustryType {
                    slug: "payment_processing".into(),
                    label: "Payment Processing".into(),
                    icon: "💰".into(),
                },
                config::IndustryType {
                    slug: "microfinance".into(),
                    label: "Microfinance".into(),
                    icon: "🤲".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Real Estate".into(),
            types: vec![
                config::IndustryType {
                    slug: "real_estate_agency".into(),
                    label: "Real Estate Agency".into(),
                    icon: "🏠".into(),
                },
                config::IndustryType {
                    slug: "property_management".into(),
                    label: "Property Management".into(),
                    icon: "🗝️".into(),
                },
                config::IndustryType {
                    slug: "construction".into(),
                    label: "Construction".into(),
                    icon: "🏗️".into(),
                },
                config::IndustryType {
                    slug: "interior_design".into(),
                    label: "Interior Design".into(),
                    icon: "🛋️".into(),
                },
                config::IndustryType {
                    slug: "cleaning_service".into(),
                    label: "Cleaning Service".into(),
                    icon: "🧹".into(),
                },
                config::IndustryType {
                    slug: "landscaping".into(),
                    label: "Landscaping".into(),
                    icon: "🌿".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Manufacturing".into(),
            types: vec![
                config::IndustryType {
                    slug: "food_production".into(),
                    label: "Food Production".into(),
                    icon: "🏭".into(),
                },
                config::IndustryType {
                    slug: "textile".into(),
                    label: "Textile & Apparel".into(),
                    icon: "🧵".into(),
                },
                config::IndustryType {
                    slug: "furniture_maker".into(),
                    label: "Furniture Maker".into(),
                    icon: "🪑".into(),
                },
                config::IndustryType {
                    slug: "printing".into(),
                    label: "Printing & Publishing".into(),
                    icon: "🖨️".into(),
                },
                config::IndustryType {
                    slug: "packaging".into(),
                    label: "Packaging".into(),
                    icon: "📦".into(),
                },
                config::IndustryType {
                    slug: "electronics_manufacturing".into(),
                    label: "Electronics Manufacturing".into(),
                    icon: "🔌".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Agriculture".into(),
            types: vec![
                config::IndustryType {
                    slug: "farm".into(),
                    label: "Farm".into(),
                    icon: "🌾".into(),
                },
                config::IndustryType {
                    slug: "greenhouse".into(),
                    label: "Greenhouse".into(),
                    icon: "🌿".into(),
                },
                config::IndustryType {
                    slug: "livestock".into(),
                    label: "Livestock".into(),
                    icon: "🐄".into(),
                },
                config::IndustryType {
                    slug: "organic_produce".into(),
                    label: "Organic Produce".into(),
                    icon: "🥬".into(),
                },
                config::IndustryType {
                    slug: "fishery".into(),
                    label: "Fishery & Aquaculture".into(),
                    icon: "🐟".into(),
                },
                config::IndustryType {
                    slug: "beekeeping".into(),
                    label: "Beekeeping".into(),
                    icon: "🐝".into(),
                },
            ],
        },
        config::IndustryGroup {
            category: "Other".into(),
            types: vec![
                config::IndustryType {
                    slug: "events_venue".into(),
                    label: "Events Venue".into(),
                    icon: "🎪".into(),
                },
                config::IndustryType {
                    slug: "photography".into(),
                    label: "Photography Studio".into(),
                    icon: "📷".into(),
                },
                config::IndustryType {
                    slug: "videography".into(),
                    label: "Videography".into(),
                    icon: "🎥".into(),
                },
                config::IndustryType {
                    slug: "charity".into(),
                    label: "Charity & Non-Profit".into(),
                    icon: "❤️".into(),
                },
                config::IndustryType {
                    slug: "religious_org".into(),
                    label: "Religious Organization".into(),
                    icon: "🕌".into(),
                },
                config::IndustryType {
                    slug: "government".into(),
                    label: "Government Agency".into(),
                    icon: "🏛️".into(),
                },
                config::IndustryType {
                    slug: "coworking".into(),
                    label: "Coworking Space".into(),
                    icon: "🖥️".into(),
                },
                config::IndustryType {
                    slug: "storage".into(),
                    label: "Storage Facility".into(),
                    icon: "🗄️".into(),
                },
                config::IndustryType {
                    slug: "laundry".into(),
                    label: "Laundry & Dry Cleaning".into(),
                    icon: "👕".into(),
                },
                config::IndustryType {
                    slug: "auto_repair".into(),
                    label: "Auto Repair Shop".into(),
                    icon: "🔧".into(),
                },
                config::IndustryType {
                    slug: "other".into(),
                    label: "Other".into(),
                    icon: "🏢".into(),
                },
            ],
        },
    ]
}
