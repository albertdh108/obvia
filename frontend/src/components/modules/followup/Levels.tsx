/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Albert D'Haen
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU Affero General Public License as published
 * by the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU Affero General Public License for more details.
 *
 * You should have received a copy of the GNU Affero General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

import React, { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button, Checkbox, Input } from "@/components/ui";
import { Textarea } from "@/components/ui/textarea";
import {
    Card,
    CardContent,
    CardHeader,
    CardTitle,
} from "@/components/ui/card.tsx";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { toast } from "@/components/ui/toast-lib";
import { handleApiResult } from "@/lib/api/handleApiResult";
import { useAppDispatch } from "@/store/hooks.ts";
import { useCan } from "@/components/modules/access/lib/use_access";
import {
    levels as loadLevels,
    saveLevels,
    saveSettings,
    settings as loadSettings,
} from "./lib/slice";
import type { LevelInput } from "./lib/service";
import type { FollowupSettings, Level } from "./lib/schemas";
import { LANGUAGES } from "./lib/helpers";

function toInput(level: Level): LevelInput {
    return {
        id: level.id,
        days: level.days,
        send_email: level.send_email,
        print_letter: level.print_letter,
        automatic: level.automatic,
        add_interest: level.add_interest,
        names: { ...level.names },
        texts: { ...level.texts },
    };
}

const FLAGS = [
    "send_email",
    "print_letter",
    "automatic",
    "add_interest",
] as const;

/**
 * The follow-up levels (Odoo: Configuration > Follow-up Levels) and the
 * settings of the follow-up: automatic mode, tolerance, consumer clause.
 */
export default function FollowupLevels() {
    const { t } = useTranslation();
    const dispatch = useAppDispatch();
    const canAdminister = useCan("followup", "administer");
    const [levels, setLevels] = React.useState<LevelInput[]>([]);
    const [settings, setSettings] = React.useState<FollowupSettings | null>(
        null,
    );
    const [lang, setLang] = React.useState<(typeof LANGUAGES)[number]>("nl");

    useEffect(() => {
        dispatch(loadLevels({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setLevels(data.map(toInput)),
                }),
            )
            .catch(() => undefined);
        dispatch(loadSettings({}))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => setSettings(data),
                }),
            )
            .catch(() => undefined);
    }, [dispatch]);

    const update = (index: number, change: Partial<LevelInput>) =>
        setLevels((current) =>
            current.map((level, i) =>
                i === index ? { ...level, ...change } : level,
            ),
        );

    const saveAllLevels = () => {
        dispatch(saveLevels({ levels }))
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setLevels(data.map(toInput));
                        toast.add({
                            type: "success",
                            title: t("followup.saved"),
                        });
                    },
                }),
            )
            .catch(() => undefined);
    };

    const saveAllSettings = () => {
        if (settings === null) return;
        dispatch(
            saveSettings({
                automatic: settings.automatic,
                tolerance: settings.tolerance,
                consumer_damages_clause: settings.consumer_damages_clause,
            }),
        )
            .unwrap()
            .then((result) =>
                handleApiResult(result, {
                    onSuccess: ({ data }) => {
                        setSettings(data);
                        toast.add({
                            type: "success",
                            title: t("followup.saved"),
                        });
                    },
                }),
            )
            .catch(() => undefined);
    };

    const last = levels[levels.length - 1];

    return (
        <div className="space-y-6">
            <Card>
                <CardHeader className="flex flex-row items-center justify-between gap-2">
                    <CardTitle>{t("followup.levels_title")}</CardTitle>
                    <div className="flex gap-1" role="tablist">
                        {LANGUAGES.map((code) => (
                            <Button
                                key={code}
                                size="sm"
                                role="tab"
                                aria-selected={lang === code}
                                variant={lang === code ? "default" : "outline"}
                                onClick={() => setLang(code)}
                            >
                                {code.toUpperCase()}
                            </Button>
                        ))}
                    </div>
                </CardHeader>
                <CardContent className="space-y-6">
                    {levels.map((level, index) => (
                        <FieldGroup
                            key={level.id ?? `new-${index}`}
                            className="grid gap-4 border-b pb-4 md:grid-cols-6"
                        >
                            <Field>
                                <FieldLabel htmlFor={`level_days_${index}`}>
                                    {t("followup.level_number", {
                                        level: index + 1,
                                    })}
                                    {" - "}
                                    {t("followup.days_after_due")}
                                </FieldLabel>
                                <Input
                                    id={`level_days_${index}`}
                                    type="number"
                                    min={0}
                                    disabled={!canAdminister}
                                    value={level.days}
                                    onChange={(e) =>
                                        update(index, {
                                            days: Number(e.target.value),
                                        })
                                    }
                                />
                            </Field>
                            <Field className="md:col-span-2">
                                <FieldLabel htmlFor={`level_name_${index}`}>
                                    {t("followup.level_name")} (
                                    {lang.toUpperCase()})
                                </FieldLabel>
                                <Input
                                    id={`level_name_${index}`}
                                    disabled={!canAdminister}
                                    value={level.names[lang] ?? ""}
                                    onChange={(e) =>
                                        update(index, {
                                            names: {
                                                ...level.names,
                                                [lang]: e.target.value,
                                            },
                                        })
                                    }
                                />
                            </Field>
                            <div className="flex flex-wrap items-end gap-4 md:col-span-3">
                                {FLAGS.map((flag) => (
                                    <label
                                        key={flag}
                                        className="flex items-center gap-2 text-sm"
                                    >
                                        <Checkbox
                                            checked={level[flag]}
                                            disabled={!canAdminister}
                                            onCheckedChange={(checked) =>
                                                update(index, {
                                                    [flag]: checked === true,
                                                })
                                            }
                                        />
                                        {t(`followup.flag.${flag}`)}
                                    </label>
                                ))}
                            </div>
                            <Field className="md:col-span-6">
                                <FieldLabel htmlFor={`level_text_${index}`}>
                                    {t("followup.level_text")} (
                                    {lang.toUpperCase()})
                                </FieldLabel>
                                <Textarea
                                    id={`level_text_${index}`}
                                    disabled={!canAdminister}
                                    value={level.texts[lang] ?? ""}
                                    onChange={(e) =>
                                        update(index, {
                                            texts: {
                                                ...level.texts,
                                                [lang]: e.target.value,
                                            },
                                        })
                                    }
                                />
                            </Field>
                            {canAdminister ? (
                                <div>
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        onClick={() =>
                                            setLevels((current) =>
                                                current.filter(
                                                    (_, i) => i !== index,
                                                ),
                                            )
                                        }
                                    >
                                        {t("followup.remove_level")}
                                    </Button>
                                </div>
                            ) : null}
                        </FieldGroup>
                    ))}
                    {canAdminister ? (
                        <div className="flex gap-2">
                            <Button
                                variant="outline"
                                onClick={() =>
                                    setLevels((current) => [
                                        ...current,
                                        {
                                            id: null,
                                            days: (last?.days ?? 0) + 15,
                                            send_email: true,
                                            print_letter: false,
                                            automatic: false,
                                            add_interest: false,
                                            names: {},
                                            texts: {},
                                        },
                                    ])
                                }
                            >
                                {t("followup.add_level")}
                            </Button>
                            <Button onClick={saveAllLevels}>
                                {t("followup.save")}
                            </Button>
                        </div>
                    ) : null}
                </CardContent>
            </Card>

            {settings !== null ? (
                <Card>
                    <CardHeader>
                        <CardTitle>{t("followup.settings_title")}</CardTitle>
                    </CardHeader>
                    <CardContent className="space-y-4">
                        <label className="flex items-center gap-2 text-sm">
                            <Checkbox
                                checked={settings.automatic}
                                disabled={!canAdminister}
                                onCheckedChange={(checked) =>
                                    setSettings({
                                        ...settings,
                                        automatic: checked === true,
                                    })
                                }
                            />
                            {t("followup.automatic_mode")}
                        </label>
                        <label className="flex items-center gap-2 text-sm">
                            <Checkbox
                                checked={settings.consumer_damages_clause}
                                disabled={!canAdminister}
                                onCheckedChange={(checked) =>
                                    setSettings({
                                        ...settings,
                                        consumer_damages_clause:
                                            checked === true,
                                    })
                                }
                            />
                            {t("followup.consumer_clause")}
                        </label>
                        <Field className="max-w-xs">
                            <FieldLabel htmlFor="followup_tolerance">
                                {t("followup.tolerance")}
                            </FieldLabel>
                            <Input
                                id="followup_tolerance"
                                disabled={!canAdminister}
                                value={settings.tolerance}
                                onChange={(e) =>
                                    setSettings({
                                        ...settings,
                                        tolerance: e.target.value,
                                    })
                                }
                            />
                        </Field>
                        {!settings.late_payment_rules ? (
                            <p className="text-sm text-muted-foreground">
                                {t("followup.no_rules")}
                            </p>
                        ) : null}
                        {canAdminister ? (
                            <Button onClick={saveAllSettings}>
                                {t("followup.save")}
                            </Button>
                        ) : null}
                    </CardContent>
                </Card>
            ) : null}
        </div>
    );
}
