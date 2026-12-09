import { t } from '@/i18n';
import React, { useState, useEffect } from "react";
import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import Image from 'next/image';

interface DiktatConfigView {
    modelMirror: boolean;
    deleteAudioAfterTranscription: boolean;
    transcriptRetentionDays: number;
    aiProvider: string;
    aiModel: string;
    aiEnabled: boolean;
}

export function About() {
    const [currentVersion, setCurrentVersion] = useState<string>('');
    const [config, setConfig] = useState<DiktatConfigView | null>(null);

    useEffect(() => {
        getVersion().then(setCurrentVersion).catch(console.error);
        invoke<DiktatConfigView>('diktat_get_config').then(setConfig).catch(console.error);
    }, []);

    return (
        <div className="p-4 space-y-4 h-[80vh] overflow-y-auto">
            <div className="text-center">
                <div className="mb-3">
                    <Image
                        src="icon_128x128.png"
                        alt="Diktino"
                        width={64}
                        height={64}
                        className="mx-auto"
                    />
                </div>
                <h1 className="text-xl font-bold text-gray-900">Diktino</h1>
                {currentVersion && <span className="text-sm text-gray-500">{t("Version")} {currentVersion}</span>}
                <p className="text-medium text-gray-600 mt-1">
                    {t("Diktate und Besprechungen werden direkt auf diesem Gerät in Text umgewandelt.")}
                </p>
            </div>

            <div className="space-y-3">
                <h2 className="text-base font-semibold text-gray-800">Datenschutz</h2>
                <ul className="list-disc pl-5 space-y-1 text-sm text-gray-700">
                    <li>{t("Die Spracherkennung läuft vollständig auf diesem Gerät.")}</li>
                    <li>{t("KI-Funktionen (Verbessern, Zusammenfassung, Protokoll) nutzen nur die KI, die Sie unter Einstellungen → KI wählen. Ohne KI wird nichts gesendet.")}</li>
                    <li>{t("Es werden keine Nutzungsdaten (Telemetrie) gesendet.")}</li>
                    {config && (
                        <>
                            <li>
                                {config.deleteAudioAfterTranscription
                                    ? t("Audioaufnahmen werden nach der Transkription automatisch gelöscht.")
                                    : t("Audioaufnahmen bleiben nach der Transkription gespeichert.")}
                            </li>
                            <li>
                                {config.transcriptRetentionDays > 0
                                    ? t("Transkripte werden nach {0} Tagen automatisch gelöscht.", config.transcriptRetentionDays)
                                    : t("Transkripte werden nicht automatisch gelöscht.")}
                            </li>
                        </>
                    )}
                </ul>
            </div>

            {config && (
                <div className="bg-gray-50 rounded p-3 text-xs text-gray-600 space-y-1">
                    <div><span className="font-semibold">KI:</span> {config.aiEnabled ? `${config.aiProvider} · ${config.aiModel}` : t("keine")}</div>
                </div>
            )}

            <div className="pt-2 border-t border-gray-200 text-center space-y-1">
                <p className="text-xs text-gray-500">
                    {t("Basiert auf Meetily von Zackriya Solutions, MIT-Lizenz.")}
                </p>
                <p className="text-xs text-gray-400">
                    {t("Freie Software für den persönlichen Gebrauch.")}
                </p>
            </div>
        </div>
    )
}
