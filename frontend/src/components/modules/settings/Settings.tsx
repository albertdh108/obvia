/*
 * This file is part of the Obvia ERP.
 *
 * Copyright (C) 2026 Kovács Dávid <kapcsolat@kovacsdavid.dev>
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

import {
    Card,
    CardHeader,
    CardContent,
    CardTitle,
} from "@/components/ui/card.tsx";
import TwoFactorSettings from "@/components/modules/two_factor/TwoFactorSettings";
import OwnerProfile from "@/components/modules/settings/owner_profile/OwnerProfile";
import InvoicingSettings from "@/components/modules/settings/invoicing/InvoicingSettings";
import {
    Accordion,
    AccordionContent,
    AccordionItem,
    AccordionTrigger,
} from "@/components/ui/accordion";
import { useTranslation } from "react-i18next";
import { Can } from "@/components/modules/access/Can";
import SmallBusinessPanel from "@/components/modules/countries/SmallBusinessPanel";
import { useCompanyPack } from "@/components/modules/countries/lib/use_company_pack";

export default function Settings() {
    const { t } = useTranslation();
    const pack = useCompanyPack();
    return (
        <>
            <Card className={"max-w-lg mx-auto"}>
                <CardHeader>
                    <CardTitle>{t("nav.settings")}</CardTitle>
                </CardHeader>
                <CardContent>
                    <Accordion type="single" collapsible>
                        <Can module="company" action="view">
                            <AccordionItem value="item-1">
                                <AccordionTrigger>
                                    {t("settings.own_data")}
                                </AccordionTrigger>
                                <AccordionContent>
                                    <OwnerProfile />
                                </AccordionContent>
                            </AccordionItem>
                        </Can>
                        <AccordionItem value="item-2">
                            <AccordionTrigger>
                                {t("settings.two_factor")}
                            </AccordionTrigger>
                            <AccordionContent>
                                <TwoFactorSettings />
                            </AccordionContent>
                        </AccordionItem>
                        <Can module="company" action="view">
                            <AccordionItem value="item-3">
                                <AccordionTrigger>
                                    {t("invoicing_settings.title")}
                                </AccordionTrigger>
                                <AccordionContent>
                                    <InvoicingSettings />
                                </AccordionContent>
                            </AccordionItem>
                        </Can>
                        {pack?.small_business_limit && (
                            // The status asks vat_returns.view.
                            <Can module="vat_returns" action="view">
                                <AccordionItem value="item-4">
                                    <AccordionTrigger>
                                        {t("small_business.title")}
                                    </AccordionTrigger>
                                    <AccordionContent>
                                        <SmallBusinessPanel />
                                    </AccordionContent>
                                </AccordionItem>
                            </Can>
                        )}
                    </Accordion>
                </CardContent>
            </Card>
        </>
    );
}
