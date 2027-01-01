// @generated automatically by Diesel CLI.

diesel::table! {
    agents (id) {
        kind -> Text,
        name -> Text,
        uri -> Text,
        id -> Uuid,
        dates -> Text,
        short_name -> Text,
        preferred_name -> Text,
        display_name -> Text,
        merged_into -> Nullable<Uuid>,
    }
}

diesel::table! {
    app_passwords (id) {
        token_hash -> Bytea,
        label -> Text,
        created_at -> Timestamptz,
        id -> Uuid,
        user_id -> Uuid,
    }
}

diesel::table! {
    classifications (id) {
        id -> Uuid,
        work_id -> Uuid,
        scheme -> Text,
        class -> Text,
        item -> Text,
        position -> Int4,
    }
}

diesel::table! {
    contributions (id) {
        role -> Text,
        position -> Int4,
        id -> Uuid,
        work_id -> Uuid,
        agent_id -> Uuid,
        instance_id -> Nullable<Uuid>,
        is_primary -> Bool,
    }
}

diesel::table! {
    covers (id) {
        id -> Uuid,
        jpeg -> Bytea,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    digital_files (id) {
        object_key -> Text,
        version -> Text,
        size -> Int8,
        media_type -> Text,
        candidate -> Nullable<Jsonb>,
        ignored -> Bool,
        present -> Bool,
        created_at -> Timestamptz,
        id -> Uuid,
        instance_id -> Nullable<Uuid>,
        cover_id -> Nullable<Uuid>,
    }
}

diesel::table! {
    holds (id) {
        pickup_by -> Nullable<Date>,
        created_at -> Timestamptz,
        id -> Uuid,
        instance_id -> Uuid,
        user_id -> Uuid,
        item_id -> Nullable<Uuid>,
    }
}

diesel::table! {
    hubs (id) {
        id -> Uuid,
        title -> Text,
        agent_id -> Nullable<Uuid>,
    }
}

diesel::table! {
    identifiers (id) {
        scheme -> Text,
        value -> Text,
        position -> Int4,
        id -> Uuid,
        instance_id -> Uuid,
        qualifier -> Text,
        invalid -> Bool,
    }
}

diesel::table! {
    instance_series (id) {
        id -> Uuid,
        instance_id -> Uuid,
        series_id -> Uuid,
        number -> Text,
        position -> Int4,
    }
}

diesel::table! {
    instances (id) {
        responsibility -> Text,
        edition -> Text,
        extent -> Text,
        sources -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        id -> Uuid,
        work_id -> Uuid,
        cover_id -> Nullable<Uuid>,
        title -> Text,
        subtitle -> Text,
        copyright -> Text,
        carriers -> Array<Nullable<Text>>,
    }
}

diesel::table! {
    items (id) {
        barcode -> Text,
        call_number -> Text,
        location -> Text,
        status -> Text,
        created_at -> Timestamptz,
        id -> Uuid,
        instance_id -> Uuid,
    }
}

diesel::table! {
    jobs (id) {
        payload -> Jsonb,
        state -> Text,
        result -> Nullable<Jsonb>,
        error -> Text,
        attempts -> Int4,
        run_at -> Timestamptz,
        created_at -> Timestamptz,
        id -> Uuid,
    }
}

diesel::table! {
    loans (id) {
        lent_on -> Date,
        due_on -> Date,
        renewals -> Int4,
        returned_on -> Nullable<Date>,
        id -> Uuid,
        item_id -> Uuid,
        user_id -> Uuid,
    }
}

diesel::table! {
    lookup_cache (source, query) {
        source -> Text,
        query -> Text,
        candidates -> Jsonb,
        fetched_at -> Timestamptz,
    }
}

diesel::table! {
    provision_activities (id) {
        id -> Uuid,
        instance_id -> Uuid,
        kind -> Text,
        place -> Text,
        agent -> Text,
        date -> Text,
        position -> Int4,
    }
}

diesel::table! {
    relations (id) {
        id -> Uuid,
        work_id -> Uuid,
        relationship -> Text,
        title -> Text,
        related_id -> Nullable<Uuid>,
        position -> Int4,
    }
}

diesel::table! {
    series (id) {
        id -> Uuid,
        title -> Text,
    }
}

diesel::table! {
    sessions (token_hash) {
        token_hash -> Bytea,
        expires_at -> Timestamptz,
        user_id -> Uuid,
    }
}

diesel::table! {
    source_limits (source) {
        source -> Text,
        next_at -> Timestamptz,
    }
}

diesel::table! {
    source_records (id) {
        source -> Text,
        source_key -> Text,
        format -> Text,
        body -> Text,
        fetched_at -> Timestamptz,
        id -> Uuid,
        instance_id -> Uuid,
    }
}

diesel::table! {
    subjects (id) {
        scheme -> Text,
        term -> Text,
        uri -> Text,
        id -> Uuid,
        kind -> Text,
    }
}

diesel::table! {
    users (id) {
        issuer -> Text,
        subject -> Text,
        name -> Text,
        email -> Text,
        librarian -> Bool,
        created_at -> Timestamptz,
        id -> Uuid,
    }
}

diesel::table! {
    work_subjects (id) {
        position -> Int4,
        id -> Uuid,
        work_id -> Uuid,
        subject_id -> Uuid,
    }
}

diesel::table! {
    works (id) {
        title -> Text,
        subtitle -> Text,
        summary -> Text,
        sources -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        id -> Uuid,
        part_number -> Text,
        part_name -> Text,
        variant_titles -> Array<Nullable<Text>>,
        languages -> Array<Nullable<Text>>,
        contents -> Array<Nullable<Text>>,
        hub_id -> Nullable<Uuid>,
        full_title -> Text,
    }
}

diesel::joinable!(app_passwords -> users (user_id));
diesel::joinable!(classifications -> works (work_id));
diesel::joinable!(contributions -> agents (agent_id));
diesel::joinable!(contributions -> works (work_id));
diesel::joinable!(digital_files -> covers (cover_id));
diesel::joinable!(digital_files -> instances (instance_id));
diesel::joinable!(holds -> instances (instance_id));
diesel::joinable!(holds -> items (item_id));
diesel::joinable!(holds -> users (user_id));
diesel::joinable!(hubs -> agents (agent_id));
diesel::joinable!(identifiers -> instances (instance_id));
diesel::joinable!(instance_series -> instances (instance_id));
diesel::joinable!(instance_series -> series (series_id));
diesel::joinable!(instances -> covers (cover_id));
diesel::joinable!(instances -> works (work_id));
diesel::joinable!(items -> instances (instance_id));
diesel::joinable!(loans -> items (item_id));
diesel::joinable!(loans -> users (user_id));
diesel::joinable!(provision_activities -> instances (instance_id));
diesel::joinable!(sessions -> users (user_id));
diesel::joinable!(source_records -> instances (instance_id));
diesel::joinable!(work_subjects -> subjects (subject_id));
diesel::joinable!(work_subjects -> works (work_id));
diesel::joinable!(works -> hubs (hub_id));

diesel::allow_tables_to_appear_in_same_query!(
    agents,
    app_passwords,
    classifications,
    contributions,
    covers,
    digital_files,
    holds,
    hubs,
    identifiers,
    instance_series,
    instances,
    items,
    jobs,
    loans,
    lookup_cache,
    provision_activities,
    relations,
    series,
    sessions,
    source_limits,
    source_records,
    subjects,
    users,
    work_subjects,
    works,
);
