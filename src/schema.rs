// @generated automatically by Diesel CLI.

diesel::table! {
    agents (id) {
        id -> Int8,
        kind -> Text,
        name -> Text,
        uri -> Text,
        uuid -> Uuid,
        dates -> Text,
        short_name -> Text,
        preferred_name -> Text,
        merged_into -> Nullable<Int8>,
        display_name -> Text,
    }
}

diesel::table! {
    app_passwords (id) {
        id -> Int8,
        token_hash -> Bytea,
        user_id -> Int8,
        label -> Text,
        created_at -> Timestamptz,
        uuid -> Uuid,
    }
}

diesel::table! {
    contributions (id) {
        id -> Int8,
        work_id -> Int8,
        agent_id -> Int8,
        role -> Text,
    }
}

diesel::table! {
    covers (id) {
        id -> Int8,
        uuid -> Uuid,
        jpeg -> Bytea,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    digital_files (id) {
        id -> Int8,
        instance_id -> Nullable<Int8>,
        object_key -> Text,
        version -> Text,
        size -> Int8,
        media_type -> Text,
        candidate -> Nullable<Jsonb>,
        ignored -> Bool,
        present -> Bool,
        created_at -> Timestamptz,
        uuid -> Uuid,
        cover_id -> Nullable<Int8>,
    }
}

diesel::table! {
    holds (id) {
        id -> Int8,
        instance_id -> Int8,
        user_id -> Int8,
        item_id -> Nullable<Int8>,
        pickup_by -> Nullable<Date>,
        created_at -> Timestamptz,
        uuid -> Uuid,
    }
}

diesel::table! {
    identifiers (id) {
        id -> Int8,
        instance_id -> Int8,
        scheme -> Text,
        value -> Text,
    }
}

diesel::table! {
    instances (id) {
        id -> Int8,
        work_id -> Int8,
        responsibility -> Text,
        edition -> Text,
        publisher -> Text,
        place -> Text,
        published -> Text,
        extent -> Text,
        carrier -> Text,
        series -> Text,
        sources -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        uuid -> Uuid,
        cover_id -> Nullable<Int8>,
    }
}

diesel::table! {
    items (id) {
        id -> Int8,
        instance_id -> Int8,
        barcode -> Text,
        call_number -> Text,
        location -> Text,
        status -> Text,
        created_at -> Timestamptz,
        uuid -> Uuid,
    }
}

diesel::table! {
    jobs (id) {
        id -> Int8,
        payload -> Jsonb,
        state -> Text,
        result -> Nullable<Jsonb>,
        error -> Text,
        attempts -> Int4,
        run_at -> Timestamptz,
        created_at -> Timestamptz,
        uuid -> Uuid,
    }
}

diesel::table! {
    loans (id) {
        id -> Int8,
        item_id -> Int8,
        user_id -> Int8,
        lent_on -> Date,
        due_on -> Date,
        renewals -> Int4,
        returned_on -> Nullable<Date>,
        uuid -> Uuid,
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
    sessions (token_hash) {
        token_hash -> Bytea,
        user_id -> Int8,
        expires_at -> Timestamptz,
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
        id -> Int8,
        instance_id -> Int8,
        source -> Text,
        source_key -> Text,
        format -> Text,
        body -> Text,
        fetched_at -> Timestamptz,
    }
}

diesel::table! {
    subjects (id) {
        id -> Int8,
        scheme -> Text,
        term -> Text,
        uri -> Text,
        uuid -> Uuid,
    }
}

diesel::table! {
    users (id) {
        id -> Int8,
        issuer -> Text,
        subject -> Text,
        name -> Text,
        email -> Text,
        librarian -> Bool,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    work_subjects (id) {
        id -> Int8,
        work_id -> Int8,
        subject_id -> Int8,
    }
}

diesel::table! {
    works (id) {
        id -> Int8,
        title -> Text,
        subtitle -> Text,
        language -> Text,
        summary -> Text,
        lcc -> Text,
        ddc -> Text,
        sources -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        uuid -> Uuid,
    }
}

diesel::joinable!(app_passwords -> users (user_id));
diesel::joinable!(contributions -> agents (agent_id));
diesel::joinable!(contributions -> works (work_id));
diesel::joinable!(digital_files -> covers (cover_id));
diesel::joinable!(digital_files -> instances (instance_id));
diesel::joinable!(holds -> instances (instance_id));
diesel::joinable!(holds -> items (item_id));
diesel::joinable!(holds -> users (user_id));
diesel::joinable!(identifiers -> instances (instance_id));
diesel::joinable!(instances -> covers (cover_id));
diesel::joinable!(instances -> works (work_id));
diesel::joinable!(items -> instances (instance_id));
diesel::joinable!(loans -> items (item_id));
diesel::joinable!(loans -> users (user_id));
diesel::joinable!(sessions -> users (user_id));
diesel::joinable!(source_records -> instances (instance_id));
diesel::joinable!(work_subjects -> subjects (subject_id));
diesel::joinable!(work_subjects -> works (work_id));

diesel::allow_tables_to_appear_in_same_query!(
    agents,
    app_passwords,
    contributions,
    covers,
    digital_files,
    holds,
    identifiers,
    instances,
    items,
    jobs,
    loans,
    lookup_cache,
    sessions,
    source_limits,
    source_records,
    subjects,
    users,
    work_subjects,
    works,
);
